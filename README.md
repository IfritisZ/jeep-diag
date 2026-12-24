# openOBD

Open source car diagnostics for any OBD adapter. A desktop app for Mac, Windows and Linux that reads the trouble
codes of every control unit it can reach, live sensors, and data specific to each model.

**[Download the latest version](https://github.com/IfritisZ/openOBD/releases/latest)** ·
[User guide](docs/user-guide.md) · [Supported cars](docs/supported-cars.md) · [Contributing](CONTRIBUTING.md)

[![Demo: reading a car, what to check, recording live and clearing codes](docs/video/openobd-demo.gif)](docs/video/openobd-demo.mp4)

**[Watch it with sound](docs/video/openobd-demo.mp4)** (26 seconds, simulated cars) · [Video credits](docs/video/CREDITS.md)

The app is in English and Spanish. English arrives with the version after 0.17.0; until then, build it from source.

## What it does

- Reads active, stored, pending and permanent codes, and explains them.
- Shows engine sensors, internal checks, part numbers and software versions.
- Records live data, with charts and automatic marking of possible gearbox slip.
- Runs guided tests: slip, battery and alternator, idle, and pedal.
- Clears codes, after saving what was there and reading again to confirm.
- On the Jeep Wrangler JK it also changes options, such as LED bulbs, and saves a copy of the gearbox software.
- Includes a simulator with three cars, so it can be tried without a car or an adapter.

It does not move parts, load software, or touch the immobiliser. See [what it can send to a car](docs/safety.md).

## Install

Get the file for your system from the [latest release](https://github.com/IfritisZ/openOBD/releases/latest):

| System | File | Notes |
|---|---|---|
| Mac (Apple Silicon and Intel, macOS 12 or later) | `…-mac.tar.gz` | Open it and move the app to Applications. The first time, macOS says it does not know the developer: allow it in System Settings → Privacy & Security |
| Windows (64-bit) | `…-windows.exe` | Nothing to install |
| Linux (x86-64) | `…-linux` | Make it executable. Your user needs access to the serial port: the `dialout` group on Debian and Ubuntu |

The project used to be called Jeep Diag, and the files of releases up to 0.16.0 still carry that name. The app
checks for new versions when it opens and offers to install them; it never does so by itself.

## Adapters

**Only a vLinker FS over USB has been tested on real cars.** The app is written for any ELM327-compatible adapter:

| Adapter | Status |
|---|---|
| vLinker FS (USB) | Tested on real cars |
| OBDLink and other vLinkers over USB | Same commands. Untested |
| ELM327 over USB | Reads. Cannot change Wrangler options or reach the second network in Ford and Mazda. Tested only against a simulated adapter |
| Classic Bluetooth | Pair it in the system and it shows up in the list. Untested |
| Wi-Fi | Press "My adapter is Wi-Fi". Untested with a real one |
| Bluetooth LE (the ones that need a phone app) | Not supported yet |

## Cars

| Car | What works | Status |
|---|---|---|
| Jeep Wrangler JK (2007 to 2018) | Everything: 12 control units, clearing, guides, options, gearbox software copy | Tested on two 2012 diesel JKs |
| Mazda CX-5 (2017 onwards) | Codes from up to 14 control units, model data, tyre pressures, odometer | Reading tested on a 2022 CX-5. Clearing untested |
| Hyundai Accent sedan (2018 to 2022) | Codes from up to 10 control units, model data, odometer | **Untested** |
| About 570 more models from 52 makes | Codes and model data, from a public library | **Untested** |
| Any other car with a CAN network (almost all since 2008) | Engine and gearbox: codes, sensors and checks | OBD standard |
| Older cars, without CAN | Nothing | Not supported yet |

[Supported cars](docs/supported-cars.md) separates what was confirmed on a real car from what is assumed.

Tried it on another car or adapter? [Tell us how it went](https://github.com/IfritisZ/openOBD/issues/new/choose).
**Do not upload the records folder as it is: it contains your VIN.**

## Build it

You need a recent stable [Rust](https://rustup.rs).

    git clone https://github.com/IfritisZ/openOBD.git
    cd openOBD
    cargo run --release -- --simulator        # or: --simulator cx5, --simulator accent
    cargo test

More in [CONTRIBUTING.md](CONTRIBUTING.md).

## Documentation

| | |
|---|---|
| [User guide](docs/user-guide.md) | Connecting, reading, clearing, options, files, command line |
| [Supported cars](docs/supported-cars.md) | What is confirmed, on which car, and where the rest comes from |
| [Safety](docs/safety.md) | Everything the app can send to a car, and what it never sends |
| [Architecture](docs/architecture.md) | How the code is organised |
| [Adding a car](docs/adding-a-car.md) | From a list of addresses to a drawing |
| [Releasing](docs/releasing.md) | Building, signing and publishing a version |
| [Changelog](CHANGELOG.md) | What changed in each version |

## Licence

The code is [MIT](LICENSE). The car library, `assets/cars.txt`, comes from OBDb and is
[CC BY-SA 4.0](CREDITS.md). openOBD is a personal project, not affiliated with any car or adapter maker. It can clear
codes and, on the Wrangler JK, change settings: use it at your own risk.
