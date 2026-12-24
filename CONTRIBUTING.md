# Contributing

The most useful contribution is trying the app on a car or adapter nobody has tried, and saying what happened. Use the
[car report](https://github.com/IfritisZ/openOBD/issues/new/choose) form.

## Before sharing files

**Records contain your VIN**, in plain text and also inside the raw messages, where it is easy to miss. Do not upload
the records folder. Copy only the lines that matter.

## Code

    cargo run -- --simulator          # wrangler; or: --simulator cx5, --simulator accent
    cargo test
    cargo clippy --all-targets

- Code, comments, documentation and commits are in English. Text shown in the app is plain and short,
  and goes in both languages, side by side: `t!("English", "Español")`. See `src/lang.rs`.
- New behaviour comes with a test against the simulator.
- Anything sent to a car goes through the closed lists described in [docs/safety.md](docs/safety.md). A change that
  extends what can be written needs evidence from a real car.
- Say where each address or meaning comes from, and whether it was confirmed on a real car. Do not guess.
- Never use a real VIN in tests: invent one with the serial number at zero.

Start with [docs/architecture.md](docs/architecture.md). To support a new car, see
[docs/adding-a-car.md](docs/adding-a-car.md).

## Licence

Contributions are published under the [MIT licence](LICENSE), and changes to the car library under CC BY-SA 4.0. Do not
copy data from programs or manuals that do not allow it.
