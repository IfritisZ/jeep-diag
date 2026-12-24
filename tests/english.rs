//! The English version has to be English all the way down: a complete run with each simulated car, looking for
//! Spanish in everything the app shows or writes.

use std::sync::mpsc;
use std::time::Duration;

use openobd::lang::{self, Language};
use openobd::worker::{self, Command, Event, Target};

/// Letters and words English does not have.
fn spanish(text: &str) -> Option<&str> {
    const WORDS: [&str; 24] = [
        "de", "del", "el", "la", "los", "las", "sin", "con", "una", "para", "que", "por", "auto", "motor de", "caja",
        "falla", "dato", "datos", "computador", "bloque", "rueda", "luz", "marcha", "ninguno",
    ];
    text.lines().find(|line| {
        line.contains(['á', 'é', 'í', 'ó', 'ú', 'ñ', '¿', '¡', '«'])
            || line.split(|c: char| !c.is_alphanumeric()).any(|word| WORDS.contains(&word.to_lowercase().as_str()))
    })
}

#[test]
fn a_complete_run_says_nothing_in_spanish() {
    lang::set(Language::English);
    let runs = Target::SIMULATED.into_iter().map(|car| std::thread::spawn(move || run(car.id, car.target)));
    for run in runs.collect::<Vec<_>>() {
        run.join().unwrap();
    }
}

fn run(id: &str, target: Target) {
    let root = std::env::temp_dir().join(format!("openobd-english-{id}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
    commands.send(Command::Connect(target)).unwrap();
    commands.send(Command::ReadAll).unwrap();
    let report = loop {
        match events.recv_timeout(Duration::from_secs(60)).expect("the thread stopped answering") {
            Event::Module(report) => {
                let shown = format!("{}\n{}\n{}\n{}", report.module.name, report.module.what, report.basis(), report.summary());
                assert_eq!(spanish(&shown), None, "{id}");
            }
            Event::Error(why) => assert_eq!(spanish(&why), None, "{id}"),
            Event::ReadFinished { report: Some(path) } => break std::fs::read_to_string(path).unwrap(),
            _ => {}
        }
    };
    assert!(report.contains("== The car =="), "{report}");
    assert_eq!(spanish(&report), None, "{id}:\n{report}");
    std::fs::remove_dir_all(&root).unwrap();
}
