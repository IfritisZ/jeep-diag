# Changelog

Versions up to 0.15.0 were published as Jeep Diag.

## [0.18.0] - 2026-12-24

- The app is now also in English: screens, codes, guides, reports and files.
- It starts in the computer's language. Whoever already used it stays in Spanish, and it can be changed on the start
  screen or with `--language`.
- Update notes come in both languages.

## [0.17.0] - 2026-12-24

- The whole project is now called openOBD: program, files, packages and code. Installed copies can still update.
- New installations save their records in `openOBD`. Whoever already has a `JeepDiag` folder keeps using it.
- The simulator is now a list of cars with a single button.
- Command line options in English: `--simulator [CAR]`, `--console`, `--port` and `--seconds`.
- Code comments and documentation in English.

## [0.16.0] - 2026-12-24

- The app is now called openOBD and works with other cars, not only the Wrangler.
- Mazda CX-5: 14 control units, with its own drawing. Read on a real 2022 CX-5.
- Hyundai Accent 2018 to 2022: control units, data and drawing. Untested on a real car.
- Library with hundreds of models from 52 makes, untested.
- Warns when the ignition is only halfway on.
- Open source under the MIT licence.

## [0.15.0] - 2026-12-22

- The drawing shows the configured wheel height and axle ratio.
- Compares your tyres with what the car believes it has.

## [0.14.0] - 2026-12-22

- Learns new options in the dashboard, radio and TIPM by comparing before and after.
- Each option appears in the control unit it belongs to.

## [0.13.0] - 2026-12-22

- Car options: LED lights, fog lights, turn signal, compass, steering wheel and tyre pressure.
- Steering and tyre pressure now explain why they return no codes.
- Shows the configured wheel size and axle ratio.

## [0.12.0] - 2026-12-22

- The app updates itself from GitHub.
- LED bulb option for low and high beams.
- Addresses of seven more control units, confirmed on a 2012 JK.
