# Conductor CSP Architecture

## Status
Draft — under active design as part of #134.

## Overview

The Conductor is the central message router in `mush-core`. Today it is a
monolith: it owns all engine threads, all channel pairs, and all business
logic for MIDI, audio, file I/O, and UX concerns.

The goal of #134 is to reduce the Conductor to a **topology manager and
fan-out router** — a thin shell that wires engines together and routes
commands to the right inbox. No engine logic lives in the Conductor.

The model is **Communicating Sequential Processes (CSP)**: each engine is
an independent process with a typed inbox and a shared outbox. Engines do
not call each other directly. All coordination is through channels.

---

## Engine Topology

```
                        ┌─────────────┐
  Shell / Plugin ──────▶│  Conductor  │
                        │  (router)   │
                        └──────┬──────┘
                               │ Command
               ┌───────────────┼───────────────┐
               ▼               ▼               ▼
        ┌─────────────┐ ┌─────────────┐ ┌─────────────┐
        │ MIDI Engine │ │Audio Engine │ │ File Engine │
        │             │ │             │ │             │
        └──────┬──────┘ └──────┬──────┘ └──────┬──────┘
               │               │               │
               └───────────────┼───────────────┘
                               │ EngineUpdate
                        ┌──────▼──────┐
                        │  Ux Engine  │
                        │ (sink/view) │
                        └─────────────┘
```

---

## Engines

### MIDI Engine
Owns MIDI port enumeration, input/output handles, playback, recording,
monitoring, and real-time send. Runs on a dedicated thread with RT
priority elevation.

### Audio Engine
Owns audio host and device enumeration, audio playback and recording.
Runs on a dedicated thread.

### File Engine
Owns all format I/O — `.mid`, `.mudl`. Neither the MIDI nor Audio engine
touches the filesystem directly. The File engine calls into
`midi::serial::{load, save}` as an implementation detail.

### Ux Engine
Owns subscriptions, the live view TUI, sinks, and shell integration.
Receives all `EngineUpdate` output from the other engines and routes it
to subscribers.

---

## Channel Model

Each engine has:
- **Inbox** — `tokio::sync::mpsc::Receiver<EngineCommand>` where
  `EngineCommand` is the engine-specific variant of `Command`
  (e.g. `MidiCommand`, `AudioCommand`).
- **Outbox** — a shared `tokio::sync::broadcast::Sender<EngineUpdate>`
  that all engines write to. The Ux engine holds the matching
  `Receiver`.

The Conductor holds the sending half of each engine inbox and the
receiving half of the top-level `Command` channel from the shell layer.

```
Shell ──▶ Sender<Command> ──▶ Conductor ──▶ Sender<MidiCommand>  ──▶ MIDI Engine
                                        ──▶ Sender<AudioCommand> ──▶ Audio Engine
                                        ──▶ Sender<FileCommand>  ──▶ File Engine

MIDI Engine  ──▶ ╮
Audio Engine ──▶ ├──▶ broadcast::Sender<EngineUpdate> ──▶ Ux Engine
File Engine  ──▶ ╯
```

---

## RT Boundary Contract

The MIDI engine thread is RT-priority elevated. The following rules apply
at the RT boundary:

- **No allocation** on the hot path (no `Vec`, `String`, `Box`).
- **No blocking** — no mutex locks, no file I/O, no syscalls except
  `write` to the MIDI port.
- **No `unwrap`** on the hot path — errors are sent back via the outbox
  as `EngineUpdate::Error`.
- Channel sends on the hot path use `try_send` — a full inbox is an
  overrun, logged and dropped, never blocked on.
- `crossbeam::ArrayQueue` is used for lock-free transfer across the RT
  boundary where needed.

---

## Timeline Bus

The in-memory timeline is owned by the MIDI engine. Other engines access
it only through messages — there is no shared reference. The File engine
requests a snapshot via `FileCommand::SaveMidi` / `FileCommand::SaveMudl`
and receives the serialised bytes back through the outbox.

This is a **decision point** — see open questions below.

---

## Migration Path

1. ✅ Module layout matches proposed structure
2. ✅ `Command` enum and per-engine command types defined
3. ⬜ Engine interfaces (inbox/outbox types) defined in code
4. ⬜ Timeline bus representation finalised
5. ⬜ RT boundary contract enforced by type (not just convention)
6. ⬜ MIDI engine extracted end-to-end as proof of concept
7. ⬜ Audio engine extracted
8. ⬜ File engine extracted
9. ⬜ Conductor reduced to topology manager + fan-out
10. ⬜ Ux engine extracted

---

## Open Questions

1. **Timeline ownership** — does the File engine receive a cloned snapshot
   or does it hold a read lock? Clone is safer at the RT boundary but
   expensive for large timelines.
2. **`MidiCommand::Send`** — currently `Vec<u8>`. Replace with
   `MidiMessage` once `mush-core::midi::types::MidiMessage` is defined.
3. **Ux engine inbox** — does the Ux engine receive `UxCommand` through
   the same routing path, or does the shell layer talk to it directly?
