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

```┌─────────────────┐
  Shell / Plugin ──────▶│    Conductor    │
                        │    (router)     │
                        └────────┬────────┘
                                 │ Command
          ┌──────────────────────┼─────────────────────┐
          ▼                      ▼                      ▼
   ┌─────────────────┐    ┌─────────────┐       ┌─────────────┐
   │Transport Engine │    │ File Engine │       │  Ux Engine  │
   │  - clock        │    │  - .mid     │       │  (sink/view)│
   │  - cpal callback│    │  - .mudl    │       └──────▲──────┘
   │  - RT priority  │    └─────────────┘              │
   │                                 │ EngineUpdate
   └────────┬────────┘                                 │
            │ tick                                     │
     ┌──────┴──────┐                                   │
     ▼             ▼                                   │
┌─────────┐  ┌───────────┐                             │
│  MIDI   │  │   Audio   │─────────────────────────────┘
│ Engine  │  │  Engine   │
└─────────┘  └───────────┘
```

---

## Engines

### Transport Engine

Owns the clock, the cpal callback, RT priority elevation, sample position
counter, BPM. No other engine owns time. `Play`, `Stop`, `Seek`, and `SetBpm`
are handled here.

This is the single RT boundary in the system. All RT rules apply to the
Transport engine thread only.

### MIDI Engine

Owns MIDI port enumeration, input/output handles, event scheduling,
recording, monitoring, and real-time send. Schedules events against ticks
received from the Transport engine. Does not own the clock.

### Audio Engine

Owns audio host and device enumeration. Renders into buffers provided by
the Transport engine. Does not own the clock.

### File Engine

Owns all format I/O — `.mid`, `.mudl`. Neither the MIDI nor Audio engine
touches the filesystem directly. The File engine calls into
`midi::serial::{load, save}` as an implementation detail.

### Ux Engine

Owns subscriptions, the live view TUI, sinks, and shell integration.
Receives all `EngineUpdate` output from the other engines and routes it
to subscribers. Receives `UxCommand` through the standard Conductor
routing path — the shell does not talk to the Ux engine directly.

---

## Channel Model

Each engine has:

- **Inbox** — `tokio::sync::mpsc::Receiver<EngineCommand>` where
  `EngineCommand` is the engine-specific variant of `Command`
  (e.g. `MidiCommand`, `AudioCommand`, `TransportCommand`).
- **Outbox** — a shared `tokio::sync::broadcast::Sender<EngineUpdate>`
  that all engines write to. The Ux engine holds the matching
  `Receiver`.

The Conductor holds the sending half of each engine inbox and the
receiving half of the top-level `Command` channel from the shell layer.

```
Shell ──▶ Sender<Command> ──▶ Conductor ──▶ Sender<TransportCommand> ──▶ Transport Engine
                                        ──▶ Sender<MidiCommand>      ──▶ MIDI Engine
                                        ──▶ Sender<AudioCommand>     ──▶ Audio Engine
                                        ──▶ Sender<FileCommand>      ──▶ File Engine
                                        ──▶ Sender<UxCommand>        ──▶ Ux Engine

Transport Engine ──▶ ╮
MIDI Engine      ──▶ ├──▶ broadcast::Sender<EngineUpdate> ──▶ Ux Engine
Audio Engine     ──▶ ├──▶
File Engine      ──▶ ╯
```

The RT→MIDI path uses `crossbeam::ArrayQueue<MidiEvent>` — lock-free,
allocation-free, nanosecond latency. The Clock pushes events; `MidiEngineRt`
pops them. A broadcast tick bus was considered and rejected: async wakeup
jitter (~1ms) is unacceptable for a MIDI sequencer targeting sub-100µs accuracy.

---

## RT Boundary Contract

The RT boundary is owned exclusively by the Transport engine. The
following rules apply to the Transport engine thread:

- **No allocation** on the hot path (no `Vec`, `String`, `Box`).
- **No blocking** — no mutex locks, no file I/O, no syscalls except
  `write` to the audio buffer and the `ArrayQueue`.
- **No `unwrap`** on the hot path — errors are sent back via the outbox
  as `EngineUpdate::Error`.
- Channel sends on the hot path use `try_send` — a full inbox is an
  overrun, logged and dropped, never blocked on.
- `crossbeam::ArrayQueue` is used for lock-free transfer across the RT
  boundary where needed.

The MIDI and Audio engines are **not** RT-elevated. They receive ticks
from the Transport engine and schedule work accordingly.

---

## Timeline Bus

The in-memory timeline is owned by the MIDI engine. Other engines access
it only through messages — there is no shared reference. The File engine
requests a snapshot via `FileCommand::SaveMidi` / `FileCommand::SaveMudl`
and receives a **cloned** copy of the timeline. Clone cost is negligible
for realistic session sizes (~50 µs at 10,000 events) and save operations
are initiated when the clock is stopped.

---

## Startup Sequence

At v1.0 the Conductor starts first. The shell connects via ZMQ after the
Conductor is running. There is no "start if not running" logic in the
Conductor — that is a shell-layer concern for post-v1.0.

---

## Decisions

| #   | Decision                                                                                                  |
| --- | --------------------------------------------------------------------------------------------------------- |
| 1   | Timeline access from File engine is a clone — no shared reference, no read lock                           |
| 2   | `MidiCommand::Send` is `Vec<u8>` until `mush-core::midi::types::MidiMessage` is defined in a dedicated PR |
| 3   | Ux engine receives `UxCommand` through the standard Conductor routing path                                |
| 4   | Transport engine is the single RT boundary — MIDI and Audio engines are not RT-elevated                   |
| 5   | `Play`, `Stop`, `Seek`, `SetBpm` are `TransportCommand` variants — not owned by MIDI or Audio             |
| 6   | CSP over Actor model — fixed topology, RT boundary constraints, no framework needed                       |

---

## Migration Path

1. ✅ Module layout matches proposed structure
2. ✅ `Command` enum and per-engine command types defined
3. ✅ Engine interfaces (inbox/outbox types) defined in code
4. ✅ Timeline bus representation finalised
5. ✅ RT boundary contract enforced by type (not just convention)
6. ✅ Transport engine extracted end-to-end as proof of concept
7. ⬜ MIDI engine extracted
8. ⬜ Audio engine extracted
9. ⬜ File engine extracted
10. ⬜ Conductor reduced to topology manager + fan-out
11. ⬜ Ux engine extracted---

## Implementation Notes

### MidiEngine / AudioEngine — struct shape during extraction

`MidiEngine` and `AudioEngine` currently derive or implement `Default` for use
as synchronous command evaluators. Adding CSP fields (`inbox`, `outbox`) breaks
`Default` because channel endpoints cannot be default-constructed.

**Decision:** Drop `#[derive(Default)]` and implement `Default` manually,
delegating to `new()` with stub channel endpoints. This is a step 3 shim —
the manual `Default` impl is removed in step 7/8 when the sync evaluator
methods are deleted and the struct is fully CSP.

**Do not** wrap channels in `Option` to preserve `Default` — that adds unwrap
noise to `run()` and obscures the invariant that a running engine always has
a live inbox.

**Long-term shape (post step 7/8):**
`MidiEngineState` (pure data, `Default`) + `MidiEngine` (CSP wrapper, owns
state + channels). Split deferred until extraction — premature now.