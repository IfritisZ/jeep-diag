//! Guided tests. They command nothing on the car: the person does something (starts it, presses, drives) and
//! the app looks at what happened in the recorded data.

use crate::live::{COOLANT, LIMP, PEDAL, RATIO, RPM, SPEED, Sample, VOLTAGE};
use crate::pids::number;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Slip,
    Battery,
    Idle,
    Pedal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Good,
    Watch,
    Bad,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub level: Level,
    pub title: String,
    pub findings: Vec<String>,
}

/// How a test is going.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// What to do now.
    pub now: String,
    pub fraction: f32,
    pub verdict: Option<Verdict>,
}

impl Check {
    pub const ALL: [Self; 4] = [Self::Slip, Self::Battery, Self::Idle, Self::Pedal];

    pub fn name(self) -> &'static str {
        match self {
            Self::Slip => t!("Gearbox slip", "Patinaje de la caja"),
            Self::Battery => t!("Battery and alternator", "Batería y alternador"),
            Self::Idle => t!("Engine idle", "Motor en ralentí"),
            Self::Pedal => t!("Accelerator pedal", "Pedal del acelerador"),
        }
    }

    pub fn purpose(self) -> &'static str {
        match self {
            Self::Slip => t!("Looks for moments when the revs rise but the speed does not.", "Busca momentos en que las revoluciones suben sin que suba la velocidad."),
            Self::Battery => t!("Compares the voltage with the engine off and running.", "Compara el voltaje con el motor apagado y encendido."),
            Self::Idle => t!("Checks that the engine runs smoothly and at the right temperature.", "Mira si el motor gira parejo y a buena temperatura."),
            Self::Pedal => t!("Checks that the pedal sensor rises and falls without jumps.", "Revisa que el sensor del pedal suba y baje sin saltos."),
        }
    }

    pub fn place(self) -> &'static str {
        match self {
            Self::Slip => t!("Driving", "Manejando"),
            Self::Battery => t!("Stopped", "Detenido"),
            Self::Idle => t!("Stopped, engine running", "Detenido, motor encendido"),
            Self::Pedal => t!("Stopped, engine off", "Detenido, motor apagado"),
        }
    }

    pub fn steps(self) -> Vec<&'static str> {
        match self {
            Self::Slip => vec![
                t!("One person drives and another watches the screen.", "Una persona maneja y otra mira la pantalla."),
                t!("Accelerate gently and evenly until you have gone through every gear.", "Acelera suave y parejo hasta pasar por todas las marchas."),
                t!("Repeat it several times, slowing down too.", "Repite varias veces, también bajando la velocidad."),
            ],
            Self::Battery => vec![
                t!("Turn off the engine and the lights, and leave the key ON.", "Apaga el motor y las luces, y deja la llave en ON."),
                t!("Wait until the app asks for it, then start the engine.", "Espera a que la app lo pida y enciende el motor."),
                t!("Let it run without touching the accelerator.", "Déjalo andando sin acelerar."),
            ],
            Self::Idle => vec![
                t!("Engine running and already warm, shifter in P.", "Motor encendido y ya caliente, palanca en P."),
                t!("Air conditioning off.", "Aire acondicionado apagado."),
                t!("Do not touch the accelerator for 20 seconds.", "No toques el acelerador durante 20 segundos."),
            ],
            Self::Pedal => vec![
                t!("Key ON with the engine off, shifter in P.", "Llave en ON con el motor apagado, palanca en P."),
                t!("Press the accelerator slowly to the floor and release it.", "Pisa el acelerador lento hasta el fondo y suéltalo."),
                t!("Do it twice.", "Hazlo dos veces."),
            ],
        }
    }

    /// The value this test needs on every pass, if it is not RPM or speed.
    pub fn focus(self) -> Option<usize> {
        match self {
            Self::Slip => None,
            Self::Battery => Some(VOLTAGE),
            Self::Idle => Some(COOLANT),
            Self::Pedal => Some(PEDAL),
        }
    }

    /// The driving test does not end by itself: the person stops it.
    pub fn runs_until_stopped(self) -> bool {
        self == Self::Slip
    }

    pub fn evaluate(self, samples: &[Sample]) -> Progress {
        match self {
            Self::Slip => slip(samples),
            Self::Battery => battery(samples),
            Self::Idle => idle(samples),
            Self::Pedal => pedal(samples),
        }
    }
}

const RUNNING: f64 = 400.0;

fn waiting(now: &str, fraction: f32) -> Progress {
    Progress { now: now.into(), fraction: fraction.clamp(0.0, 1.0), verdict: None }
}

fn done(level: Level, title: &str, findings: Vec<String>) -> Progress {
    Progress { now: t!("Done", "Listo").into(), fraction: 1.0, verdict: Some(Verdict { level, title: title.into(), findings }) }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

/// Consecutive seconds, up to the end, in which a condition holds.
fn steady_seconds(samples: &[Sample], holds: impl Fn(&Sample) -> bool) -> f64 {
    let Some(last) = samples.last() else { return 0.0 };
    let since = samples.iter().rev().take_while(|s| holds(s)).last();
    since.map_or(0.0, |s| last.seconds - s.seconds)
}

fn battery(samples: &[Sample]) -> Progress {
    const REST_SECONDS: f64 = 5.0;
    const RUN_SECONDS: f64 = 12.0;
    let is_off = |s: &Sample| s.get(RPM).is_some_and(|r| r < 50.0);
    let is_on = |s: &Sample| s.get(RPM).is_some_and(|r| r > RUNNING);
    // The last time it was off, not counting what came before that.
    let Some(last_off) = samples.iter().rposition(is_off) else {
        return waiting(t!("Turn off the engine and leave the key ON.", "Apaga el motor y deja la llave en ON."), 0.0);
    };
    let first_off = samples[..last_off].iter().rposition(is_on).map_or(0, |i| i + 1);
    let off = &samples[first_off..=last_off];
    let mut rest: Vec<f64> = off.iter().filter(|s| is_off(s)).filter_map(|s| s.get(VOLTAGE)).collect();
    let rest_seconds = samples[last_off].seconds - off[0].seconds;
    let started = samples[last_off..].iter().any(is_on);
    if rest_seconds < REST_SECONDS || rest.len() < 3 {
        let now = if started { t!("Turn off the engine and leave the key ON.", "Apaga el motor y deja la llave en ON.") } else { t!("Leave the engine off, with the key ON.", "Deja el motor apagado, con la llave en ON.") };
        return waiting(now, (rest_seconds / REST_SECONDS * 0.4).min(0.4) as f32);
    }
    if !started {
        return waiting(t!("Now start the engine.", "Ahora enciende el motor."), 0.4);
    }
    let run_seconds = steady_seconds(samples, is_on);
    if run_seconds < RUN_SECONDS {
        return waiting(t!("Let it run, without accelerating.", "Déjalo andando, sin acelerar."), 0.4 + (run_seconds / RUN_SECONDS * 0.6) as f32);
    }
    // For the first seconds after starting, the alternator is still settling.
    let from = samples.last().map_or(0.0, |s| s.seconds) - RUN_SECONDS / 2.0;
    let run: Vec<f64> = samples.iter().filter(|s| s.seconds >= from).filter_map(|s| s.get(VOLTAGE)).collect();
    if run.is_empty() {
        return done(Level::Watch, t!("Could not be measured", "No se pudo medir"), vec![t!("The engine does not report its voltage.", "El motor no informa su voltaje.").into()]);
    }

    // The median ignores the momentary drop while cranking.
    rest.sort_by(f64::total_cmp);
    let volts = rest[rest.len() / 2];
    let (state, mut level) = match volts {
        v if v >= 12.2 => (t!("battery charged", "batería cargada"), Level::Good),
        v if v >= 11.8 => (t!("battery low", "batería con poca carga"), Level::Watch),
        _ => (t!("battery flat or worn out", "batería descargada o gastada"), Level::Bad),
    };
    let mut findings = vec![tf!("Engine off: {} V, {state}.", "Motor apagado: {} V, {state}.", number(volts))];
    let volts = mean(&run);
    let (state, seen) = match volts {
        v if v > 15.0 => (t!("the alternator overcharges", "el alternador carga de más"), Level::Bad),
        v if v >= 13.2 => (t!("the alternator charges well", "el alternador carga bien"), Level::Good),
        v if v >= 12.8 => (t!("the alternator charges too little", "el alternador carga poco"), Level::Watch),
        _ => (t!("the alternator is not charging", "el alternador no está cargando"), Level::Bad),
    };
    findings.push(tf!("Engine running: {} V, {state}.", "Motor encendido: {} V, {state}.", number(volts)));
    level = worst(level, seen);
    findings.push(t!("If the car has just been driven, the resting value reads higher than it really is.", "Si el auto acaba de andar, el valor en reposo sale más alto de lo real.").into());
    findings.push(t!("General limits for 12 V batteries, not Jeep factory values.", "Límites generales para baterías de 12 V, no valores de fábrica de Jeep.").into());
    let title = match level {
        Level::Good => t!("Battery and alternator are fine", "Batería y alternador bien"),
        Level::Watch => t!("Worth checking", "Conviene revisar"),
        Level::Bad => t!("There is an electrical problem", "Hay un problema eléctrico"),
    };
    done(level, title, findings)
}

fn worst(a: Level, b: Level) -> Level {
    if a as u8 >= b as u8 { a } else { b }
}

fn idle(samples: &[Sample]) -> Progress {
    const SECONDS: f64 = 20.0;
    let resting = |s: &Sample| {
        s.get(RPM).is_some_and(|r| (RUNNING..1400.0).contains(&r)) && s.get(SPEED).is_some_and(|v| v == 0.0)
    };
    let seconds = steady_seconds(samples, resting);
    if seconds < SECONDS {
        let now = match samples.last().and_then(|s| s.get(RPM)) {
            Some(r) if r < RUNNING => t!("Start the engine and do not accelerate.", "Enciende el motor y no aceleres."),
            _ if seconds < 1.0 => t!("Stop, and release the accelerator.", "Detente, y suelta el acelerador."),
            _ => t!("Hold it there. Measuring.", "Quieto así. Estoy midiendo."),
        };
        return waiting(now, (seconds / SECONDS) as f32);
    }
    let from = samples.last().map_or(0.0, |s| s.seconds) - SECONDS;
    let window: Vec<&Sample> = samples.iter().filter(|s| s.seconds >= from).collect();
    let rpm: Vec<f64> = window.iter().filter_map(|s| s.get(RPM)).collect();
    let (low, high) = rpm.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let spread = high - low;
    let (mut level, state) = match spread {
        s if s <= 60.0 => (Level::Good, t!("runs smoothly", "gira parejo")),
        s if s <= 120.0 => (Level::Watch, t!("runs slightly rough", "gira algo disparejo")),
        _ => (Level::Bad, t!("runs rough", "gira disparejo")),
    };
    let mut findings = vec![tf!("Average {} RPM, between {} and {}: {state}.", "Promedio {} RPM, entre {} y {}: {state}.",
        number(mean(&rpm).round()),
        number(low.round()),
        number(high.round())
    )];
    if let Some(t) = window.iter().rev().find_map(|s| s.get(COOLANT)) {
        let (state, seen) = match t {
            t if t > 108.0 => (t!("too hot, turn off the engine", "demasiado caliente, apaga el motor"), Level::Bad),
            t if t >= 75.0 => (t!("normal temperature", "temperatura normal"), Level::Good),
            _ => (t!("engine still cold, repeat when warm", "motor todavía frío, repite en caliente"), Level::Watch),
        };
        findings.push(tf!("Coolant at {} °C: {state}.", "Refrigerante a {} °C: {state}.", number(t)));
        level = worst(level, seen);
    }
    let title = match level {
        Level::Good => t!("Normal idle", "Ralentí normal"),
        Level::Watch => t!("Worth checking", "Conviene revisar"),
        Level::Bad => t!("The engine is not right", "El motor no está bien"),
    };
    done(level, title, findings)
}

fn pedal(samples: &[Sample]) -> Progress {
    let track: Vec<f64> = samples.iter().filter_map(|s| s.get(PEDAL)).collect();
    let Some(&rest) = track.first() else {
        return waiting(t!("Waiting for the pedal reading.", "Esperando el dato del pedal."), 0.0);
    };
    if samples.last().and_then(|s| s.get(RPM)).is_some_and(|r| r > RUNNING) {
        return waiting(t!("Turn off the engine and leave the key ON.", "Apaga el motor y deja la llave en ON."), 0.0);
    }
    // Each press counts when it comes back down to rest.
    let mut presses = 0;
    let mut down = false;
    for &v in &track {
        if v > rest + 35.0 {
            down = true;
        } else if down && v < rest + 4.0 {
            down = false;
            presses += 1;
        }
    }
    if presses < 2 {
        let now = match (presses, down) {
            (_, true) => t!("Release it slowly.", "Suéltalo despacio."),
            (0, _) => t!("Press slowly to the floor.", "Pisa lento hasta el fondo."),
            _ => t!("Once more.", "Una vez más."),
        };
        return waiting(now, (presses as f32 + if down { 0.5 } else { 0.0 }) / 2.0);
    }
    let top = track.iter().copied().fold(f64::MIN, f64::max);
    // A single reading far from both neighbours, on the same side, is a dropout.
    let jumps = track
        .windows(3)
        .filter(|w| {
            let (a, b) = (w[1] - w[0], w[1] - w[2]);
            a.abs() > 12.0 && b.abs() > 12.0 && a.signum() == b.signum() && (w[0] - w[2]).abs() < 12.0
        })
        // The tip of a quick press is also a maximum; a dropout falls downwards.
        .filter(|w| w[1] < w[0])
        .count();
    let mut findings = vec![tf!("Rest at {} %, floor at {} %.", "Reposo en {} %, fondo en {} %.", number(rest), number(top))];
    let (level, title) = if jumps > 0 {
        findings.push(tf!("{jumps} dropouts in the signal: pedal sensor or wiring.", "{jumps} cortes en la señal: sensor o cable del pedal."));
        (Level::Bad, t!("The pedal signal jumps", "La señal del pedal salta"))
    } else {
        findings.push(t!("It rose and fell without dropouts, and came back to rest.", "Subió y bajó sin cortes, y volvió al reposo.").into());
        (Level::Good, t!("Pedal is fine", "Pedal bien"))
    };
    done(level, title, findings)
}

/// A moment when the RPM rose on its own and came back down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flare {
    pub seconds: f64,
    pub kmh: f64,
    /// Revolutions above what that gear called for.
    pub excess: f64,
}

/// In an engaged gear, RPM divided by km/h does not change. If it rises and comes back within a couple of
/// seconds, at the same speed, something let go. A normal shift does not match, because it moves from one
/// value to another and stays there.
pub fn flares(samples: &[Sample]) -> Vec<Flare> {
    const AROUND: f64 = 2.0;
    const RISE: f64 = 1.12;
    let track: Vec<(f64, f64, f64)> =
        samples.iter().filter_map(|s| Some((s.seconds, s.get(RATIO)?, s.get(SPEED)?))).collect();
    let mut found: Vec<Flare> = Vec::new();
    for (i, &(t, ratio, kmh)) in track.iter().enumerate() {
        if kmh < 20.0 || found.last().is_some_and(|f| t - f.seconds < AROUND) {
            continue;
        }
        let before = track[..i].iter().rev().take_while(|p| t - p.0 <= AROUND);
        let after = track[i + 1..].iter().take_while(|p| p.0 - t <= AROUND);
        // Only the peak: nothing higher around it until the ratio comes back down.
        let base = before.clone().map(|p| p.1).fold(f64::MAX, f64::min);
        let mut settled = None;
        for p in after {
            if p.1 > ratio {
                break;
            }
            if p.1 * RISE < ratio {
                settled = Some(p);
                break;
            }
        }
        let is_top = before.clone().take_while(|p| p.1 * RISE >= ratio).all(|p| p.1 <= ratio);
        let same_speed = |other: f64| (other - kmh).abs() < kmh * 0.12;
        let start_speed = before.clone().find(|p| p.1 * RISE < ratio).map(|p| p.2);
        if let (Some(end), Some(start)) = (settled, start_speed)
            && is_top
            && base * RISE < ratio
            && same_speed(end.2)
            && same_speed(start)
        {
            found.push(Flare { seconds: t, kmh, excess: (ratio - base) * kmh });
        }
    }
    found
}

fn slip(samples: &[Sample]) -> Progress {
    const ENOUGH: f64 = 90.0;
    let moving: f64 = samples
        .windows(2)
        .filter(|w| w[1].get(SPEED).is_some_and(|v| v >= 20.0))
        .map(|w| (w[1].seconds - w[0].seconds).min(1.0))
        .sum();
    let flares = flares(samples);
    let limp = samples.iter().find(|s| s.get(LIMP).is_some_and(|v| v > 0.0)).map(|s| s.seconds);
    let marks = samples.iter().filter(|s| s.marked).count();
    let mut findings: Vec<String> = flares
        .iter()
        .take(6)
        .map(|f| {
            tf!("{}: at {} km/h, {} RPM too many.", "{}: a {} km/h, {} RPM de más.", clock(f.seconds), number(f.kmh), number(f.excess.round()))
        })
        .collect();
    if flares.len() > 6 {
        findings.push(tf!("And {} more; they are all in the Live charts.", "Y {} más; están todos en los gráficos de En vivo.", flares.len() - 6));
    }
    if let Some(t) = limp {
        findings.push(tf!("{}: the gearbox went into limp mode (unconfirmed reading).", "{}: la caja entró en modo de emergencia (dato sin confirmar).", clock(t)));
    }
    if marks > 0 {
        let moments = if marks == 1 { t!("1 moment", "1 momento").to_owned() } else { tf!("{marks} moments", "{marks} momentos") };
        findings.push(tf!("You marked {moments} by hand.", "Marcaste {moments} a mano."));
    }
    let verdict = if !flares.is_empty() {
        findings.push(t!("This is what a slip looks like, but so does a very quick double shift: compare it with what you felt.", "Un patinaje se ve así, pero también un doble cambio muy rápido: compáralo con lo que sentiste.").into());
        let title = match flares.len() {
            1 => t!("1 possible slip", "1 posible patinaje").to_owned(),
            n => tf!("{n} possible slips", "{n} posibles patinajes"),
        };
        Some(Verdict { level: Level::Bad, title, findings })
    } else if limp.is_some() {
        Some(Verdict { level: Level::Bad, title: t!("It went into limp mode", "Entró en modo de emergencia").into(), findings })
    } else if moving >= ENOUGH {
        findings.push(t!("This does not rule out the problem: if the fault did not show up on this drive, it cannot be seen.", "No descarta el problema: si la falla no apareció en este recorrido, no se puede ver.").into());
        Some(Verdict { level: Level::Good, title: t!("No slips on this drive", "Sin patinajes en este recorrido").into(), findings })
    } else {
        None
    };
    let now = if moving < 1.0 { t!("Start driving.", "Empieza a manejar.") } else { t!("Keep driving and vary your speed.", "Sigue manejando y cambia de velocidad.") };
    Progress { now: now.into(), fraction: (moving / ENOUGH).min(1.0) as f32, verdict }
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::CHANNELS;

    /// A recording with ten readings per second.
    fn record(seconds: f64, values: impl Fn(f64) -> Vec<(usize, f64)>) -> Vec<Sample> {
        (0..(seconds * 10.0) as usize)
            .map(|i| {
                let t = i as f64 / 10.0;
                let mut row = vec![None; CHANNELS.len()];
                for (channel, value) in values(t) {
                    row[channel] = Some(value);
                }
                if let (Some(rpm), Some(kmh)) = (row[RPM], row[SPEED])
                    && kmh >= 10.0
                {
                    row[RATIO] = Some(rpm / kmh);
                }
                Sample { seconds: t, values: row, raw_blocks: [None, None, None], named: Vec::new(), marked: false }
            })
            .collect()
    }

    #[test]
    fn a_normal_shift_is_not_a_slip() {
        // 3rd, 4th, and a downshift to 3rd.
        let drive = record(30.0, |t| {
            let kmh = 50.0 + t;
            let ratio = if (10.0..20.0).contains(&t) { 27.0 } else { 38.0 };
            vec![(SPEED, kmh), (RPM, kmh * ratio)]
        });
        assert_eq!(flares(&drive), []);
    }

    #[test]
    fn revs_that_rise_alone_and_return_are_a_slip() {
        let drive = record(30.0, |t| {
            let bump = if (12.0..13.5).contains(&t) { ((t - 12.0) / 1.5 * std::f64::consts::PI).sin() } else { 0.0 };
            vec![(SPEED, 60.0), (RPM, 60.0 * 38.0 + bump * 900.0)]
        });
        let found = flares(&drive);
        assert_eq!(found.len(), 1);
        assert!((found[0].seconds - 12.8).abs() < 0.3, "{found:?}");
        assert!((found[0].excess - 900.0).abs() < 40.0, "{found:?}");
        assert_eq!(Check::Slip.evaluate(&drive).verdict.unwrap().title, "1 posible patinaje");
    }

    #[test]
    fn a_short_clean_drive_gives_no_verdict() {
        let drive = record(30.0, |_| vec![(SPEED, 60.0), (RPM, 2000.0)]);
        assert_eq!(Check::Slip.evaluate(&drive).verdict, None);
    }

    #[test]
    fn battery_needs_both_moments() {
        let car = |rest: f64, running: f64| {
            record(30.0, move |t| {
                if t < 8.0 { vec![(RPM, 0.0), (VOLTAGE, rest)] } else { vec![(RPM, 780.0), (VOLTAGE, running)] }
            })
        };
        let level = |samples: &[Sample]| Check::Battery.evaluate(samples).verdict.map(|v| v.level);
        assert_eq!(level(&car(12.5, 14.1)), Some(Level::Good));
        assert_eq!(level(&car(12.5, 12.4)), Some(Level::Bad));
        assert_eq!(level(&car(12.0, 14.1)), Some(Level::Watch));
        assert_eq!(level(&car(12.5, 14.1)[..75]), None);
        // With the engine already running half of the test is missing: it asks to switch it off.
        let already_on = record(20.0, |_| vec![(RPM, 780.0), (VOLTAGE, 14.1)]);
        assert_eq!(Check::Battery.evaluate(&already_on).now, "Apaga el motor y deja la llave en ON.");
        // And if it is then switched off and started, the test completes.
        let restarted = record(40.0, |t| {
            if (10.0..18.0).contains(&t) { vec![(RPM, 0.0), (VOLTAGE, 12.5)] } else { vec![(RPM, 780.0), (VOLTAGE, 14.1)] }
        });
        assert_eq!(level(&restarted), Some(Level::Good));
    }

    #[test]
    fn idle_judges_how_even_it_runs() {
        let engine = |swing: f64, coolant: f64| {
            record(25.0, move |t| {
                vec![(RPM, 780.0 + swing * (t * 3.0).sin()), (SPEED, 0.0), (COOLANT, coolant)]
            })
        };
        let level = |samples: &[Sample]| Check::Idle.evaluate(samples).verdict.map(|v| v.level);
        assert_eq!(level(&engine(10.0, 88.0)), Some(Level::Good));
        assert_eq!(level(&engine(90.0, 88.0)), Some(Level::Bad));
        assert_eq!(level(&engine(10.0, 40.0)), Some(Level::Watch));
        assert_eq!(level(&engine(10.0, 88.0)[..100]), None);
    }

    #[test]
    fn pedal_cuts_are_found() {
        let press = |t: f64| 15.0 + 70.0 * (t * std::f64::consts::PI / 5.0).sin().max(0.0);
        let clean = record(20.0, |t| vec![(RPM, 0.0), (PEDAL, press(t % 10.0))]);
        assert_eq!(Check::Pedal.evaluate(&clean).verdict.unwrap().level, Level::Good);
        let cut = record(20.0, |t| {
            vec![(RPM, 0.0), (PEDAL, if (t - 2.0).abs() < 0.04 { 15.0 } else { press(t % 10.0) })]
        });
        assert_eq!(Check::Pedal.evaluate(&cut).verdict.unwrap().level, Level::Bad);
        assert_eq!(Check::Pedal.evaluate(&clean[..60]).verdict, None);
    }
}
