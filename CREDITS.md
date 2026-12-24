# Credits and licences

openOBD's code is under the MIT licence (see `LICENSE`). The following comes from other projects.

## Car library: OBDb

`assets/cars.txt` is derived from [OBDb](https://github.com/OBDb), by its contributors, under the
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) licence. Its per-model files were merged into a single
one, in another format and without the data that could not be read with read requests.
**That file keeps the CC BY-SA 4.0 licence**, different from the code's.

## Control unit addresses: opendbc

Some of the addresses in `assets/cars.txt` and `src/mazda.rs` come from
[opendbc](https://github.com/commaai/opendbc), MIT licence, Copyright (c) 2020, Comma.ai, Inc.

## Trouble codes in English: dtc-database

`assets/codes_makes.txt` comes from [dtc-database](https://github.com/Wal33D/dtc-database), MIT licence,
Copyright (c) 2024 Wal33D (Waleed Judah).

## Interface and NAG1 gearbox

- [rust-glass](https://github.com/MasterKPG/rust-glass), MIT or Apache 2.0.
- The order of the gearbox data was documented by
  [Ultimate-NAG52](https://github.com/rnd-ash/ultimate-nag52-fw). None of its code was copied.

## Text of the MIT licence

It applies to opendbc and dtc-database, each with its copyright line above:

> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
> 
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
> 
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.
