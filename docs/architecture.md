# Architecture

A single Rust crate, `openobd`: a library, a program (`src/main.rs`) and three helper examples. The window uses
[rust-glass](https://github.com/MasterKPG/rust-glass).

## Layers

    ui / console      what the person sees
    worker            the thread that talks to the car: receives commands, sends events
    vehicle / live    what is asked, and in which order
    elm               the adapter: addresses, networks, long messages
    link              the cable or Wi-Fi: bytes in, bytes out

The window never waits for the car. It sends a `worker::Command` and receives `worker::Event`s.

## Modules

| Module | What it does |
|---|---|
| `link` | Serial port and Wi-Fi |
| `elm` | Conversation with the ELM327 adapter, ISO-TP, 11 and 29-bit addresses, second network |
| `request` | Read requests and the fixed clearing commands |
| `vehicle` | Which car it is, its control units, reading codes, identification and VIN |
| `library` | The car library: makes, models, queries and conversions |
| `lang` | The two languages: `t!`, `tf!` and `Text` keep both versions of a text side by side |
| `mazda` | Mazda addresses and where each came from |
| `dtc`, `guide` | Trouble codes: decoding, names, and what to check first |
| `pids` | Standard engine sensors |
| `live`, `checks` | Recording, and the guided tests over what was recorded |
| `clear` | Clearing codes |
| `settings`, `learn` | Wrangler options, and options learned by comparing |
| `backup`, `software` | Copy of the gearbox software, and its dates against the bulletins |
| `explore`, `odometer`, `knowledge` | Raw data, finding the odometer, and what is remembered per car |
| `car` | The car details shown on the drawing and in the report |
| `recorder` | Files saved on disk |
| `update` | New versions: signature, download and replacement |
| `sim` | Simulated cars behind a simulated adapter |
| `shape`, `jeep`, `suv`, `sedan`, `raster` | The drawings and their volume |
| `ui` | The window |

## Data

| File | Contents | Edited by hand |
|---|---|---|
| `assets/cars.txt` | Car library | No, by `tools/library.py` |
| `assets/codes_makes.txt` | The rest of the codes, only in English, standard and per make | No, by `tools/library.py` |
| `assets/codes_en.txt`, `assets/codes_es.txt` | Standard codes the app explains, in each language | Yes, both |
| `assets/codes_jk_en.txt`, `assets/codes_jk_es.txt` | Wrangler JK codes, in each language | Yes, both |
| `assets/public_key.txt` | Key that verifies updates | No |

They are compiled into the program. What is learned from each car is kept apart, in `autos/VIN.txt` inside the user's
records folder. Anyone can edit that file, so everything read from it goes through the same read-only checks.

To rebuild the library, download the OBDb, opendbc and dtc-database files and run:

    python3 -I tools/library.py OBDB OPENDBC CODES

## Tests

- Unit tests live next to the code.
- `tests/simulated_car.rs` and `tests/other_cars.rs` run whole sessions against `sim` and check what was sent.
- `tests/english.rs` runs the three simulated cars in English and looks for Spanish in the results.
- `cargo run --example screenshots -- FOLDER [part] [en|es]` saves every screen as an image, without a window.
