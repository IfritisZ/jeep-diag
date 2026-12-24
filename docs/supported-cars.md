# Supported cars

The tests run against a simulated car built on the same assumptions as the app. That they pass shows the program
works, **not** that a real car answers that way. This page keeps the two apart.

## Mazda CX-5 (2017 onwards)

![A simulated Mazda CX-5](images/cx5.jpg)

Read for real on 2026-12-24: a 2022 petrol AWD CX-5 with a vLinker FS. Of the 14 listed control units 11 answered, and
searching found another 8. The front radar, the camera and the tailgate did not answer: it is unknown whether that car
lacks them or they are at another address. The odometer matched between the engine and the dashboard. Clearing codes is
untested.

## Hyundai Accent sedan (2018 to 2022)

![A simulated Hyundai Accent](images/accent.jpg)

**Untested on a real car.** You choose it from the list, because the VIN gives the make but not the model. Addresses
and data come from [OBDb](https://github.com/OBDb) and from CarCoding's table. Six queries were confirmed there by other
owners; the rest are labelled "sin confirmar" (unconfirmed) and may not answer or may give a wrong value. In some real
Accents only the engine and the gearbox answered.

## Jeep Wrangler JK (2007 to 2018)

| Item | Status |
|---|---|
| Engine sensors, RPM, speed, VIN | OBD standard. **Tested on a real 2012 JK** (2026-12-21) |
| Engine and gearbox addresses (`7E0`, `7E1`) | OBD standard. **Confirmed on a real 2012 JK** |
| TIPM address (`620`/`504`) | **Confirmed on a real 2012 JK**. It rejects reading codes with `18 02` and accepts `18 00` |
| The other 9 control units | **Eight confirmed on a real 2012 JK** (2026-12-22): ABS, ESM, CCN, ORC, HVAC, RADIO, WCM and SAS. The SAS identifies itself but returns no codes: the ABS stores them. The TPM did not answer, and that car's configuration says it has none. From a [public Chrysler table](https://carcoding.app/en/ecu/brand/fca/) |
| Addresses by generation | The VIN tells a JK from a JL (2018 onwards), and each has its own set. The JK part worked on a real car; the JL one, only in the simulator |
| **Buscar otros** (find others) | Tries 8 more control units from that table, `7E2`–`7E7` and `740`–`7BF`. Between `600` and `6FF` it only uses addresses from the table, because the car's normal messages travel there |
| Internal checks and measurements (services 01 and 06) | OBD standard. Names outside the standard are shown as the manufacturer's |
| Names of the Jeep's own codes | Index of the 2012 service manual, translated. Some may differ in other years |
| Clearing commands | OBD standard for the engine; the usual KWP and UDS ones for the rest, which some control unit might reject |
| Reading codes over KWP2000 | DaimlerChrysler standard: `18 00` for Chrysler units and `18 02` for Mercedes ones. `18 01` and `18 03` are never used: they return every possible code, not the ones that failed |
| Dates and numbers of the gearbox software | Mercedes format, from a public project, and the UDS standard. **Unconfirmed**; if the length does not match, the raw bytes are shown |
| Gearbox software bulletins (2012 to 2015) | Published by NHTSA, checked in December 2026: 21-033-14, 21-035-15 and 21-026-15 |
| Model, year and doors from the VIN | Chrysler's tables |
| Engine from the VIN | NHTSA's public decoder, year by year. If it disagrees, it says "sin reconocer" (not recognised) |
| Security Gateway | Arrived in 2018 with the JL. Deduced from the year, not measured |
| Odometer | Located with what the dashboard shows. **Unconfirmed on this car** |
| Live gearbox data (gear, N2, N3, limp mode) | Byte order from the original Mercedes gearbox. **Unconfirmed** |
| Options | See the [user guide](user-guide.md#options) |

## Library cars

About 570 more models from 52 makes, from public projects. **None has been tested with this app.** Many names are in
English. "Read all" asks for the main values; "Read again", for all of them. For the Wrangler the library adds engine
data and the gearbox oil temperature, without replacing anything already tested.

## Any other car

With a CAN network, the engine and gearbox are read through the OBD standard. Cars without CAN, almost all of those
before 2008, cannot be read.
