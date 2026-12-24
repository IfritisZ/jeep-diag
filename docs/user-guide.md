# User guide

The app's screens are in Spanish; this guide quotes the buttons as they appear, with their meaning.

## Connect

![Start screen, with the adapter on top and the simulator below](images/start.jpg)

1. Plug the adapter into the car's OBD connector, almost always under the steering wheel, and into the computer.
2. Turn the key to ON. The engine may be off. In cars with a start button, press it twice without the brake: with
   the ignition halfway on, the gearbox may answer while the engine does not, and the app says so.
3. Choose the adapter and press **Conectar** (connect).

- **USB** adapters appear by themselves when plugged in.
- **Classic Bluetooth**: pair it in the system first; then it is in the list.
- **Wi-Fi**: join the adapter's network and press **Mi adaptador es Wi-Fi**. Almost all use `192.168.0.10:35000`.
- **Bluetooth LE** does not work yet.

If nobody answers at 500 kbit/s with 11-bit addresses, the app tries 29-bit addresses (Honda and others) and
250 kbit/s.

### Without a car

Under **¿Sin el auto a mano?** (no car at hand?) choose one of the simulated cars and press **Abrir simulador**. The
data is invented, and every screen says so.

## Which car it is

The app reads the VIN when it connects. It recognises a Wrangler or a CX-5 by itself. In the rest the VIN gives the
make but hardly ever the model, so you choose it from a list once and it is remembered for that car.

| | Wrangler JK | CX-5, Accent and library cars | Not recognised |
|---|---|---|---|
| Standard OBD engine and gearbox | yes | yes | yes |
| Codes of the other control units | 12 | the ones known for the make | **Buscar otros** |
| Model data | yes, to be confirmed | yes, to be confirmed | no |
| Clearing codes | all except airbags | engine and gearbox only | engine and gearbox only |
| Guides, options, wheels and axle, gearbox software copy, live gear | yes | no | no |

The list combines the control units of all the make's models. Those that do not answer are hidden: normally that
car does not have them.

## Read

- **Leer todo** (read all) goes through every control unit. **Leer este** reads one, with all of its model data.
- **Buscar otros** (find others) asks at the addresses the app does not know. It takes a couple of minutes, with the
  car stopped. In Ford and Mazda it also covers the second network, if the adapter can switch to it (vLinker, OBDLink).
- Codes that point to the same thing are grouped. The most common ones on the Wrangler say what they mean and what
  to check first. A faulty light is shown in red on the drawing.
- **Odometer**: if the car does not give it directly, **Buscarlo** (find it) asks what the dashboard shows and looks
  for that number. It is done once per car.
- **Explorar** (explore) shows which raw data a control unit returns and which bytes change. Touch a byte to give it
  a name, unit and scale. Only with the car stopped, and never on the airbags.

## Record live

![Live charts of a simulated drive, with a possible slip marked](images/live.jpg)

**Grabar en vivo** records RPM, speed and the ratio between them, and marks possible slips. **Marcar falla** (mark
fault) leaves a mark at that moment. Someone else must handle the computer while you drive.

**Pruebas** (tests) guides you through slip, battery and alternator, idle and pedal tests. They command nothing: you
act and the app measures.

## Clear codes

In the **Códigos** tab of each control unit. In the engine it also turns off the check engine light.

- Key ON and engine off. If the engine does not confirm it, nothing is cleared.
- What was there is saved first, in `antes_de_borrar_*.txt`. If it cannot be saved, nothing is cleared.
- One control unit at a time, and it is read again afterwards. If the fault is still there the code comes back, and
  the app says so.
- Airbags can never be cleared. Outside the Wrangler, only the engine and the gearbox.
- Clearing the engine resets its internal checks, which complete again as you drive.

## Wrangler JK only

### Options

In the **Datos** tab: lights in the TIPM (*Fusibles y central*), compass in the dashboard, steering wheel buttons in
the radio. **Leer opciones** only reads and saves. Each option then has its own button, which also undoes it. Needs an
adapter with ST commands (vLinker FS, OBDLink).

| Option | Status |
|---|---|
| LED low beams | **Worked on a real 2012 JK** (2026-12-22): B162C and B1630 stopped appearing |
| LED high beams | It was saved on that JK, but B1634 and B1638 came back |
| Fog lights with high beams, one-touch turn signal, tyre pressure, compass and temperature, steering wheel buttons | Read on a real JK. **Changing them is untested** |

The key and the immobiliser are left out on purpose, and so is anything not located with certainty.

**Ruedas y diferencial** (wheels and axle ratio) shows what the car believes it has, also on the drawing. Type the
size written on your tyre to see whether it matches: if not, the gearbox may report P0731 or P0732 without slipping.
It is only shown, because the gearbox keeps another copy and how to change both is not known.

### Teaching it a new option

In the dashboard, the radio and the TIPM: **Tomar la foto** (take the snapshot), change **one single thing** in the
dashboard menu or with another program, and **Comparar**. If a single value changed, give it a name, and from then on
it can be changed and undone from the app.

- The app only writes one of the two values that car has already had.
- The odometer has to be located first: data containing it is never touched.
- **Untested on a real car.** Writing this way worked on the TIPM; the dashboard and the radio might reject it.

### Copy of the gearbox software

In the gearbox's **Ficha** tab, **Guardar una copia del programa**. It only reads: it opens a session, unlocks the
gearbox with the public EGS53 key and copies its memory to `copia_TCM_N.bin`. The unlock level, the session and the
address range come from public sources and are **not confirmed on a real car**. Loading software is not implemented.

## Files

Everything is saved in the `openOBD` folder of your user, one subfolder per connection. If you used the app when it was
called Jeep Diag, it keeps using your `JeepDiag` folder.

| File | Contents |
|---|---|
| `informe_N.txt` | Codes and sensors |
| `antes_de_borrar_*.txt` | What was there before clearing |
| `datos_N.csv` | Recordings, with semicolons and decimal commas |
| `explorar_*.txt` | Raw data and its changes |
| `configuracion_TIPM_N.txt` | Options read, and what changed |
| `trafico.txt` | Every message sent and received |
| `autos/VIN.txt` | What the app learned about that car |

**They contain your VIN, in text and also inside the raw messages.** Careful when sharing them.

Nothing about the car is sent over the internet. The app only connects to GitHub to look for new versions.

## Command line

    openobd                                   open the window
    openobd --simulator [wrangler|cx5|accent] open the window with a simulated car
    openobd --port 192.168.0.10:35000         connect to that port or Wi-Fi address on opening
    openobd --console                         read everything without a window
    openobd --console --seconds 30            and record 30 seconds

On a Mac the program is inside the app: `/Applications/openOBD.app/Contents/MacOS/openobd`.
