# Adding a car

Most cars need no code: if the model is in [OBDb](https://github.com/OBDb), it is already in the library or enters by
rebuilding it. Give a car its own list when you know its control units better than the library does.

1. **Try it with the library.** Choose the model, press "Leer todo" and then "Buscar otros". The report
   (`informe_N.txt`) says which addresses answered. That is the best evidence there is.
2. **List its control units** in `src/vehicle.rs`, as `MAZDA` and `ACCENT` do: short name, name, address, and the
   source of that address. Short names must not repeat in the list, because what is learned is stored under them.
3. **Recognise it.** If the VIN gives the model, add it to `src/library.rs`, as the CX-5 does. If not, the person
   chooses it from the list.
4. **Add its data.** Data goes into OBDb, so other projects benefit, and arrives here with `tools/library.py`. Do not
   edit `assets/cars.txt` by hand.
5. **Simulate it.** Add a `Kind` in `src/sim.rs`, a `Target` in `src/worker.rs` and an entry in `Target::SIMULATED`:
   with that it appears in the app's list and in `--simulator`. Use an invented VIN with the serial number at zero.
6. **Test it** in `tests/other_cars.rs`: it is recognised, its codes are read, nothing sent writes, and the airbags are
   only read.
7. **Draw it**, if you like: `src/suv.rs` and `src/sedan.rs` are examples in metres. Without a drawing, a reference one
   without dimensions is shown.
8. **Document it** in [supported-cars.md](supported-cars.md), saying what was tested, on which car and year, and with
   which adapter. If nobody has tried it, write "untested".

Clearing codes and changing options do not come with a new car. Extending them needs evidence from a real car and its
own review: see [safety.md](safety.md).
