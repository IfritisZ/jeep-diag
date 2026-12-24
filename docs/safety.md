# What openOBD can send to a car

By default it only reads. Everything it can send comes from closed lists in four files; there is no way to type a
free message, and tests check every message sent to the simulated cars.

| File | What it allows | Where |
|---|---|---|
| `src/request.rs` | Read requests: only services that read | Any car |
| `src/request.rs`, used by `src/clear.rs` | Three fixed commands to clear codes | Engine and gearbox in any car; on the Wrangler, also the other control units except the airbags |
| `src/backup.rs` | Open a session, unlock and read the gearbox memory | Wrangler JK |
| `src/settings.rs` | Open a session, write one configuration block, close it | Wrangler JK |

## What it never sends

- Anything to the airbags other than reading.
- Commands to move parts, reset a control unit or run routines.
- Software: the gearbox copy only reads.
- Changes to the key or the immobiliser.

## Rules before changing something

1. The user asked for it and confirmed it in a dialog.
2. The key is ON and the engine is off, confirmed by the engine itself.
3. What was there is already saved on disk. If it cannot be saved, nothing is sent.
4. Afterwards it is read again, and the screen shows what the car says now, not that the command was accepted.

For options, the block written always comes from that same car seconds earlier, with only that option's bits changed. If
the result differs from what was requested, the previous block is put back. The first configuration ever read is kept
and never overwritten.

## What this does not guarantee

Most cars in the library have never been tried. A read can still produce an unexpected reaction: there are reports of
brake and steering units storing a code after being asked for data they do not know, which is why unconfirmed queries
leave those units out. Do not use the app while driving alone, and use it at your own risk.

To report a problem, see [SECURITY.md](../SECURITY.md).
