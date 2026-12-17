# Design

Architecture reference for **mush**, for contributors and AI-assisted sessions.
It describes the **target** architecture (issue #134) and marks what is
implemented. Decisions live in [`DECISIONS.md`](./DECISIONS.md). The Live View
feature is in [`live-view.md`](./live-view.md).

Status: the `refactor/extract_transport_engine` branch is in progress and does
not build. "Implemented" below means "present on that branch".

---

## Purpose

mush is a MIDI and audio workstation engine with several shells. At v1.0 each
shell binary embeds the engine (`mush-core`) in-process. After v1.0 the engine
becomes a standalone `mush-server`, and shells become clients.

---

## Crates

| Crate | Type | Role | Internal deps |
|-------|------|------|---------------|
| `mush-core` | lib | Conductor, engines, RT contexts, ZMQ transport, live view | `mudld`, `mush-midi-codec` |
| `mush-midi-codec` | lib | Parse and format raw MIDI messages for the CLI. Leaf crate. | none |
| `mudld` | lib | `.mudl` (KDL) codec, used for the KDL step of `.mudl` load and save | none |
| `mish-shell` | bin | MIDI REPL (reedline) | `mush-core`, codec |
| `mash-shell` | bin | Audio REPL (partial) | `mush-core` |
| `mush-shell` | bin | Combined REPL | `mush-core`, codec |
| `nu_plugin_midi` | bin | Nushell MIDI plugin | `mush-core`, codec |
| `nu_plugin_live_audio` | bin | Nushell audio plugin (partial) | `mush-core` |
| `mush-tracing` | lib | Tracing setup, optional `tokio-console` feature | none **(unverified)** |
| `log-alsa` | lib | Workspace member. Currently not a dependency of `mush-core`. | none **(unverified)** |
| `tests` | test | Workspace integration tests | shells, plugins |

`midi::serial` in `mush-core` converts between the in-memory timeline and
`midly` (`.mid`). `mudld` is called only for `.mudl` KDL conversion.

---

## Model

mush uses communicating sequential processes (CSP) with a fixed topology
(D6). Each engine is a tokio task that owns its state and has:

- one **inbox**: an `mpsc::Receiver` of its own command type
- one **outbox**: a `broadcast::Sender<EngineUpdate>` created by the engine

The Conductor owns no engine logic. It holds the inbox `Sender`s, translates
the `Command` envelope to per-engine commands, and shuts engines down. Engines
never call each other directly. They send messages.

| Engine | Command type | Update type | Owns |
|--------|--------------|-------------|------|
| Transport | `TransportCommand` | `TransportUpdate` | clock, playhead, BPM, **timeline** (D7), cpal stream |
| MIDI | `MidiCommand` | `MidiUpdate` | ports, input capture, pre-roll, record buffer |
| Audio | `AudioCommand` | `AudioUpdate` | host and device selection (placeholder at v1.0) |
| File | `FileCommand` | `FileUpdate` | file I/O and format selection |
| Ux | `UxCommand` | `UxUpdate` | subscriptions, fan-out, ZMQ publish (D16) |

`Command` and `EngineUpdate` are enums with one variant per engine, both
serde-serialisable. They are the shell-to-core wire protocol.

```text
shell --ZMQ inproc--> Conductor --per-engine mpsc--> Transport | MIDI | Audio | File | Ux
                                                        |          |       |      |      |
                                                        +-- broadcast<EngineUpdate> ---> Ux --> subscribers, ZMQ PUB
```

### Naming

- **Engine**: a tokio task with an inbox and an outbox.
- **RT context**: code running on a real-time thread. There are two (D9):
  the **Clock callback** (cpal) and the **MIDI output thread** (`MidiEngineRt`,
  `SCHED_FIFO`). The name `MidiEngineRt` is slated for a rename so that
  "Engine" is reserved for tasks.
- **Transport control task**: the `TransportEngine` tokio task. It owns the
  timeline and starts and stops the Clock. It is not RT.

---

## Real-time contract

RT contexts: the Clock callback and the MIDI output thread (D9).

Rules inside an RT context:

1. No allocation (no `Vec`, `String`, `Box`, no dropping a value that owns heap data).
2. No blocking: no mutex or `RwLock` (D10), no file I/O, no `.await`.
3. Cross to the rest of the system only through `RtQueue` and `RtSender`
   (`transport/rt.rs`).
4. Report faults by pushing a `DiagEvent` to `diag_queue` (D12). Never panic.
5. RT priority elevation may fail silently. The system must still work.

Boundary types:

- `RtQueue<T>` wraps `Arc<ArrayQueue<T>>` and exposes `push`, `force_push`, `pop`.
  Construct it off the RT thread, and drop the last handle off the RT thread.
- `RtSender<T>` wraps `mpsc::Sender<T>` and exposes only `try_send`. It is
  non-blocking, but tokio does not document it as RT-safe **(unverified)**.
- Shared atomics in `TransportState` (`playhead`, `is_playing`, `is_recording`,
  `bpm_milli`, `next_event_idx`) are RT-safe. `seek` stores `next_event_idx`
  and then `playhead`, both with `Release`. The callback must read `playhead`
  first with `Acquire`.

Planned enforcement (D20): `RtSafe` becomes a sealed, non-`unsafe` trait
requiring `Copy`, and `RtQueue` and `RtSender` bound on it. Today the marker
is implemented for every `T` and enforces nothing.

Timeline access (D10): the callback takes no lock. The Transport control task
owns the timeline and pre-fills an `RtQueue` ahead of the read head (or hands
the RT side a private copy). Today `ClockArgs` still holds
`Arc<RwLock<Vec<..>>>` and the callback try-locks it, reporting
`DiagEvent::TimelineLockMissed` on a miss. That variant should become
unreachable and be deleted when D10 lands.

`DiagEvent` variants: `MidiQueueFull`, `StatusChannelFull`, `MidiSendError`,
`TimelineLockMissed`. Both RT contexts push to it. The drain currently lives in
the Conductor and moves to a non-RT engine with step 10. `force_push` drops the
oldest diagnostic when full, and this is acceptable.

---

## Timeline ownership (D1, D7, D21)

- The Transport control task owns the timeline. It is the score the clock reads.
- MIDI sends recorded events to Transport by message. File sends loaded
  timelines to Transport by message. Nobody else holds a shared reference.
- File receives a **cloned snapshot** to save. The snapshot type carries events,
  `ticks_per_beat` and the tempo map, so `.mid` and `.mudl` output are correct
  without hidden state. Today `ticks_per_beat` is remembered from the last load
  (default 480).
- Loading a file resets the playhead (fixes #82).
- The clone cost (about 50 µs was estimated) is **unmeasured**.

---

## Data flows (target)

**Play.** Shell sends `Command::Transport(Play)`. Conductor forwards it. Transport
starts the Clock. The Clock reads upcoming events, pushes `[u8; 3]` messages to
the MIDI `RtQueue`, and `MidiEngineRt` pops them and writes to the port.
Transport emits `TransportUpdate::Started` and `Status`.

**Send raw bytes.** The shell parses with `mush-midi-codec` and sends
`MidiCommand::Send(Vec<u8>)` through the Conductor to the MIDI engine (D2).

**Monitor, Listen, Record.**

| Mode | Opens input | Feeds pre-roll | Notes |
|------|-------------|----------------|-------|
| `Monitor` | yes | no | Events are forwarded for display |
| `Listen` | yes | yes | Pre-roll autosaves to the path set by `SetAutosavePath` |
| `Record` | yes | yes | Independent of `Play` (D17). Stop saves, and replies `RecordSaved` or `RecordEmpty` |
| `Ignore` | closes | n/a | No-op if inactive |

Recording while playing is a valid state combination at v1.0. Overdub
semantics are post-v1.0. Recorded events should be timestamped against the
transport playhead, which is an atomic.

**Load and save.** `FileCommand::{LoadMidi, LoadMudl}`: File reads and parses,
then sends the timeline to Transport. `FileCommand::Save`: File requests a
snapshot from Transport and writes it. The format is chosen by extension.

**Status.** Engines publish to their own `broadcast`. Ux subscribes to every
engine outbox and fans out to in-process subscribers and the ZMQ PUB socket.
Ux must handle `RecvError::Lagged` on each receiver (D14). A `broadcast` ring
overwrites the oldest value, so updates can be lost silently without it.

---

## Ux and subscriptions (D16)

- Ux owns the subscriber list, `emit_all` and the ZMQ publish.
- Today `Conductor::subscribe(&mut self)` creates a 32-slot channel and returns
  a `SubscriptionHandle`, so in-process shells and plugins call it directly.
  The target keeps `subscribe` as a thin synchronous forwarder that sends the
  sender half to Ux in a non-serialisable registration message. The wire
  `UxCommand::Subscribe` remains for ZMQ clients.
- Shutdown is currently triggered when the last subscription closes
  (`emit_all`). The target: Ux ends its loop when it has no subscribers and the
  ZMQ side is idle, and the Conductor shuts down the other engines when Ux
  finishes.
- Subscriber channels are 32 slots, and a full one drops the update with a
  warning. Make the size configurable.

---

## Wire protocol (D19)

The envelope reserves a request ID and carries a version. Engines see plain
`Command` and `EngineUpdate`.

```rust title="crates/mush-core/src/transport/command.rs"
// crates/mush-core/src/transport/command.rs
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CommandEnvelope {
    pub version: u8,
    pub request_id: Option<u64>,
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UpdateEnvelope {
    pub version: u8,
    /// Echoes the request that caused this update. `None` if unsolicited.
    pub request_id: Option<u64>,
    pub update: EngineUpdate,
}
```

Encoding: MessagePack through `rmp_serde::to_vec` and `from_slice` with the
default configuration. Structs are written as arrays without field names, and
enum variants as integers, so **variant order and field order are part of the
wire format**. Rules:

- Append new variants at the end of an enum. Never reorder or remove.
- Never insert, remove or reorder fields inside a variant after v1.0.
- Decode failures are logged at `warn!`, never silently dropped.
- Every `Command` and `EngineUpdate` variant has a round-trip test, and a
  golden-bytes test guards the order.

Correlation is post-v1.0. Until then every reply is broadcast, and
`handle_monitor` drains the SUB backlog for up to 2 s. Before correlation is
built, make replies one-to-one (`PortGetOut` and `PortGetIn` both answer with
`PortAssignments` today).

Transport endpoints: `inproc://mush-cmd` and `inproc://mush-pub` at v1.0. After
the server split they become TCP endpoints with a host, for example
`tcp://127.0.0.1:5252` and `tcp://127.0.0.1:5253`. Moving to TCP changes the
address given to `ZmqClient::connect`, but a shell that calls `Conductor`
directly (as plugins do) must change too.

---

<!-- docs/DESIGN.md: replace "Extension points" with this -->
## Extension points

### Add a command to an existing engine (the common case)

1. `transport/command.rs`: add the variant to the engine's command enum.
2. `transport/update.rs`: add a reply variant if the command returns a result.
3. The engine's handler (`<engine>/engine.rs`): add the match arm as a `cmd_` method.
4. `ux/format.rs`: format the new update.
5. Shells and plugins: parse the input and send the command.

The Conductor does not change, because it forwards `Command::<Engine>(_)` whole.
Do not use `_ =>` arms when matching command or update enums, so that the
compiler lists every place a new variant must be handled.

Before v1.0 new variants are free. After v1.0 they change the wire protocol
(see Wire protocol).

### Add an engine (rare)

Add `FooCommand` and `FooUpdate`, one variant in each of `Command` and
`EngineUpdate`, an engine module with `create` and `run` (D13), and one arm in
the Conductor's translation table.

### Other

- New live-view mode: add a `View` variant in `ux/live_view.rs` and handle it in `render_event_row`.
- New update consumer: implement `EngineSink`. Use it for a status panel rather than raising the `ReedlineSink` channel size.

---

## Migration status (#134)

| Step | Description | Status |
|------|-------------|--------|
| 1 | Module layout (`audio/`, `midi/`, `file/`, `transport/`, `ux/`) | Done, with differences from the proposal (no `serial/convert.rs`, no `file/format.rs`) |
| 2 | Per-engine command types and envelope | Done |
| 3 | Engine stubs | `transport/engine.rs` and `file/engine.rs` exist. Constructor is `create`, not `new`. Ux has none. |
| 4 | Timeline ownership | Files moved to `transport/`. Runtime still shares `Arc<RwLock>` (D1, D7, D10 open) |
| 5 | RT boundary by type | Partial. `RtQueue` and `RtSender` exist. `RtSafe` unenforced (D20) |
| 6 | Transport extracted | Partial. Spawned engine runs Play, Stop, Seek, SetBpm. It emits no updates yet (`outbox` unused). Still has `unwrap` on the timeline lock. |
| 7 | MIDI extracted | Open **(unverified)** |
| 8 | Audio extracted | Open **(unverified)** |
| 9 | File extracted | Partial **(unverified)** |
| 10 | Conductor reduced | Open. `subs`, `emit_all` and the `DiagEvent` drain are still in `conductor.rs` |
| 11 | Ux extracted | Open |

Cleanup to land with the refactor:

- Remove `LegacyTransportCommand` (still in `transport/state.rs`) and its re-export.
- Deduplicate the stable re-exports in `lib.rs`, then remove the shims once
  downstream crates use the new paths: `format`, `shell`, `live_view`, `addrs`,
  `subscription`, `zmq_client`, `update`.
- Move `MidiEvent` and `TransportConfig` out of `state.rs`, and `Response` out of `lib.rs`.
- Move port and device selection from `TransportConfig` to the owning engines (D15, fixes #80).
- Move `PlayheadMoved` from `AudioUpdate` to `TransportUpdate` (Transport owns the playhead).
- Replace the `unwrap` calls on `RwLock` in `state.rs` and `engine.rs` (STYLE.md).
- Fix the stale `TransportCommand` doc comment that mentions a tick bus (D8).
- Add `status: u8` and a direction to `MidiUpdate::EventDispatched` (D11). Today
  the view assumes `0x90 | channel`, which is wrong for anything except note-on.
  `EventDispatched` also cannot represent CC or pitch bend.
- Validate BPM in the Transport handler. `(bpm * 1000.0) as u64` turns negative
  or NaN into 0.
- Make `play` and `stop` define playhead behaviour (cause of #82).

---

## Known issues

- #80: active MIDI port selection is not persisted across commands.
- #82: the clock position is not reset on file load.
- Platform: ALSA prints enumeration warnings to stderr on Linux. `mush-core`
  suppresses them with a `libc` fd redirect. `log-alsa` exists but is unused.
- `mask` test tasks reference packages that do not exist (`mish-midi-core`,
  `mash-audio-core`, `mush-tests`).
- `console-subscriber` is a git dependency. It blocks `cargo publish`.

---

## Out of scope for v1.0 (D22)

- Audio engine rendering and audio recording (`AudioCommand::Record`)
- Effects, and atomic multi-engine reconfiguration
- Overdub and punch-in semantics
- Request/reply correlation (the field is reserved)
- `mush-server` split

---

## Unverified items

- `DiagEvent` derives (`Copy`?) and what the Conductor drain does with each variant.
- Which crates call `Conductor::subscribe`.
- Status of MIDI, Audio and File extraction (steps 7 to 9).
- Whether `mush-core` uses `kdl` directly beyond what `mudld` provides (the grep said yes, but I haven't seen where).
- Whether the codec's message type can replace a new `MidiMessage` (D2).
- `mush-tracing` and `log-alsa` manifests.
- Clone cost of the timeline.
- RT-safety of `tokio::sync::mpsc::Sender::try_send`.
