# #134 Architecture: Conductor as CSP topology manager [OPEN]
arthurtd @ 2026-12-05T00:24:49Z

## Insight

The current conductor conflates two distinct roles:

1. **Topology manager** — setting up and reconfiguring the routing graph between processes
2. **Process executor** — doing the work of those processes inline

A conductor in the musical sense does neither — they manage the *relationship* between inputs and outputs. They don't play an instrument.

## DAW model

mush's domain maps naturally onto the way DAWs work: **sources** produce events, **sinks** consume them, **effects** transform them in between. The timeline is not a data structure owned by the conductor — it is a **bus** that processes communicate through.

\`\`\`
[Input Sources]               [Timeline Bus]          [Output Sinks]

MidiIn  ──────────────────►  ═══════════════  ──────►  MidiOut
AudioIn ──────────────────►  ═══════════════  ──────►  AudioOut
FileIn  ──────────────────►  ═══════════════  ──────►  FileOut (record/save)
                                    ▲
                               [Effects]
                              Quantise, Transform,
                              Transpose, Filter...
\`\`\`

## DAW lifecycle

- **Load time** — file sources parse MIDI/audio files and populate the timeline
- **Playback** — the clock advances a read head over the timeline, draining events to output sinks
- **Recording** — input sources direct events to a file sink; on completion the recording is populated onto the timeline as a new track
- **Live monitoring** — input sources route directly to output sinks, bypassing the timeline entirely for zero-latency performance

The clock is not a source or a sink — it is the **read head** that drives the drain rate.

## Engine model

The original MidiEngine / AudioEngine intuition was correct. It collapsed into the conductor prematurely. The right shape restores and extends it:

### Primary engines (performance-critical, RT-adjacent)
| Engine | Responsibility |
|---|---|
| \`MidiEngine\` | MIDI in/out, live path, port management |
| \`AudioEngine\` | audio in/out, clock, playback, read head |

### Secondary engines (async, not RT-critical)
| Engine | Responsibility |
|---|---|
| \`FileEngine\` | MIDI/audio file load/save, recording to disk |
| \`UxEngine\` | ZMQ, local UI, network clients |

### Future engines
| Engine | Responsibility |
|---|---|
| \`OscEngine\` | Open Sound Control |
| \`DmxEngine\` | DMX and other AV/media protocols |

Each engine is an independent \`tokio::spawn\`ed task with its own inbox and outbox. The conductor owns only the channel endpoints.

## Command model

\`TransportCommand\` is misnamed in this architecture — the conductor does not manage transport, it manages topology. Commands are reconfiguration instructions to engines:

\`\`\`rust
enum Command {
    Midi(MidiCommand),
    Audio(AudioCommand),
    File(FileCommand),
    Ux(UxCommand),
}
\`\`\`

Current \`TransportCommand\` variants redistribute naturally:

| Current | Revised |
|---|---|
| \`Play\`, \`Stop\`, \`SetBpm\`, \`Seek\` | \`AudioCommand\` |
| \`LoadMidi\`, \`LoadMudl\`, \`Save\` | \`FileCommand\` |
| \`Record\`, \`SetAutosavePath\` | \`FileCommand\` |
| \`SendMessage\`, \`MidiPortGet\`, \`MidiOutputPort\`, \`MidiInputPort\`, \`MidiDevices\` | \`MidiCommand\` |
| \`Monitor\`, \`Listen\`, \`Ignore\`, \`Receive\` | \`MidiCommand\` |
| \`AudioHost\`, \`AudioDevice\`, \`AudioDevices\`, \`AudioHosts\` | \`AudioCommand\` |

Every \`TransportCommand\` is a topology reconfiguration, not an execution order:

| Command | Topology change |
|---|---|
| \`Play\` | Activate clock read head → audio sink |
| \`Stop\` | Deactivate clock read head |
| \`Monitor\` | Activate MIDI input source, live path only |
| \`Listen\` | Activate MIDI input source → timeline |
| \`Record\` | Activate MIDI input source → file sink |
| \`LoadMidi\` | Activate file source → timeline |
| \`SendMessage\` | Direct write to MIDI output sink, bypassing timeline |
| \`MidiInputPort\` | Reconfigure MIDI input source endpoint |
| \`MidiOutputPort\` | Reconfigure MIDI output sink endpoint |

## Slim conductor

The conductor owns one \`tx\` handle per engine and the subscriber fan-out. Nothing else:

\`\`\`rust
pub struct Conductor {
    // Frontend
    transport: ZmqTransport,

    // Engine handles
    midi_tx:  mpsc::Sender<MidiCommand>,
    audio_tx: mpsc::Sender<AudioCommand>,
    file_tx:  mpsc::Sender<FileCommand>,
    ux_tx:    mpsc::Sender<UxCommand>,

    // Fan-out
    subs:      Vec<Subscription>,
    engine_rx: mpsc::Receiver<EngineUpdate>, // all engines send here
}
\`\`\`

\`handle_command\` becomes a pure translation table — no logic, no state mutation, no \`emit_all\`:

\`\`\`rust
async fn handle_command(&mut self, cmd: Command) {
    match cmd {
        Command::Midi(c)  => self.midi_tx.send(c).await,
        Command::Audio(c) => self.audio_tx.send(c).await,
        Command::File(c)  => self.file_tx.send(c).await,
        Command::Ux(c)    => self.ux_tx.send(c).await,
    }
}
\`\`\`

## RT boundary

The RT thread is not a tokio process — it cannot block, allocate, or await. It is correctly modelled as a sink with a lock-free inbox and a source with a lock-free outbox. The RT boundary is a hard membrane between the async and RT worlds:

\`\`\`
[Async world - tokio]        [RT boundary]       [Audio callback]

MidiEngine ─────────────►  ArrayQueue  ────────►  Clock/AudioCallback
                           (lock-free)              advances read head
                                                    writes diag_queue

AudioEngine ◄────────────  mpsc ◄───────────────  AudioUpdate sender
(fan-out)                  (async)                 (non-blocking send)
\`\`\`

The timeline has two representations — same data at two resolutions:
- **Async timeline** — \`Arc<RwLock<Vec<TimelineEvent<...>>>>\` — the full score
- **RT queue** — \`ArrayQueue<[u8;3]>\` — the current bar being played

The conductor configures what crosses the RT membrane at startup. It never touches it at runtime.

## Crate and module layout

The current root contains files that belong in engine modules. The proposed layout reflects the engine model:

\`\`\`
mush-core/src/
├── lib.rs
├── version.rs
├── test_utils.rs
├── conductor.rs
│
├── audio/
│   ├── mod.rs
│   ├── clock.rs          ← from root (clock.rs)
│   ├── diag.rs           ← from root (diag.rs)
│   ├── display.rs
│   ├── engine.rs
│   ├── enumerate.rs
│   ├── rt_priority.rs    ← from root (rt_priority.rs)
│   ├── timeline.rs       ← from root (timeline.rs — TimelineEvent<T> generic type)
│   └── types.rs
│
├── midi/
│   ├── mod.rs
│   ├── classify.rs
│   ├── display.rs
│   ├── engine.rs
│   ├── enumerate.rs
│   ├── input.rs
│   ├── output.rs         ← from root (midi_output.rs)
│   ├── preroll.rs
│   ├── serial/
│   │   ├── mod.rs
│   │   ├── load.rs       ← from midi/timeline.rs (load_midi, load_mudl, smf_to_timeline)
│   │   ├── save.rs       ← from midi/save.rs (save_timeline, timeline_to_smf, write_mid, write_mudl)
│   │   └── convert.rs    ← shared (bpm_to_us, samples_to_ticks, midi_message_to_payload)
│   └── types.rs
│
├── file/
│   ├── mod.rs
│   └── format.rs         ← save/load format types
│
├── transport/
│   ├── mod.rs
│   ├── command.rs        ← TransportCommand → per-engine Command enum
│   ├── state.rs          ← TransportState
│   └── update.rs         ← EngineUpdate
│
└── ux/
    ├── mod.rs
    ├── addrs.rs          ← from root
    ├── format.rs         ← from root (display formatting)
    ├── live_view.rs      ← from root
    ├── shell.rs          ← from root
    ├── sink.rs           ← from root (EngineSink trait)
    ├── subscription.rs   ← from root
    ├── zmq_client.rs     ← from root
    └── zmq_transport.rs  ← from root
\`\`\`

### Key naming corrections
- \`midi/timeline.rs\` → \`midi/serial/load.rs\` — was misnamed, contains load logic not timeline types
- \`midi/save.rs\` → \`midi/serial/save.rs\` — paired with load under serial submodule
- \`timeline.rs\` (root) → \`audio/timeline.rs\` — \`TimelineEvent<T>\` is an audio engine concern
- \`midi_output.rs\` (root) → \`midi/output.rs\` — belongs with midi module

## Relationship to #133

\`#133\` addressed immediate conductor legibility — extracting \`cmd_*\` handlers, introducing \`ConductorState\`, thinning \`handle_command\` to a 27-line router. That work stands and is the current state of the codebase. This issue describes the deeper architectural target that \`#133\` was pointing toward but could not reach without this design decision.

## Design questions to resolve before implementation

- [ ] What is the concrete representation of the timeline bus — \`broadcast\`, \`watch\`, or a custom ring buffer?
- [ ] Do effects compose as a static chain or a dynamic graph?
- [ ] How are topology changes that affect multiple engines coordinated atomically?
- [ ] Does \`TransportState\` (currently \`Arc\` shared with the RT thread) become an engine concern or remain shared state?
- [ ] What is the migration path — big bang or incremental engine extraction one at a time?

## Definition of done

- [ ] Design document agreed and merged to \`docs/architecture/conductor-csp.md\`
- [ ] \`Command\` enum and per-engine command types defined
- [ ] Engine interfaces (inbox/outbox types) defined
- [ ] Timeline bus representation decided
- [ ] RT boundary contract documented
- [ ] Migration path agreed
- [ ] At least one engine extracted end-to-end as proof of concept
- [ ] Conductor reduced to topology manager + fan-out
- [ ] Module layout matches proposed structure above

---
#1 arthurtd @ 2026-12-07T02:55:13Z
https://github.com/drumsandwires/mush/issues/134#issuecomment-7470279336

## External API surface — paths that must remain stable or be re-exported

Captured from full workspace \`use mush_core::\` audit before module reorganisation.

\`\`\`
mush_core::conductor::Conductor
mush_core::format::format_update
mush_core::shell::Shell
mush_core::addrs
mush_core::Response
mush_core::subscription::SubscriptionHandle
mush_core::transport::TransportCommand
mush_core::transport::MidiEvent
mush_core::update::{AudioUpdate, EngineUpdate, MidiUpdate}
mush_core::midi::classify::message_type
mush_core::midi::types::MidiPortDirection
mush_core::zmq_client::{ZmqClient, ZmqSubscriber}
\`\`\`

### Notes
- \`mush_core::conductor::Conductor\` is imported directly in \`nu_plugin_live_audio\` and \`nu_plugin_midi\` — plugins construct the conductor directly. This coupling will need revisiting when the engine model lands.
- All 12 paths must either stay at their current module path or be covered by \`pub use\` re-exports in \`lib.rs\` for the duration of the module reorganisation.
- Re-export shims should be removed in a follow-on PR once downstream crates are updated to the new paths.

---
#2 arthurtd @ 2026-12-07T13:43:42Z
https://github.com/drumsandwires/mush/issues/134#issuecomment-7483926709

## Architecture document drafted

`docs/CLEANUP.md` added to the branch — covers engine topology, channel model, RT boundary contract, timeline bus, migration path, and open questions.

**Three open questions to resolve before step 3 (engine interfaces):**

1. **Timeline ownership** — cloned snapshot vs read lock for File engine access
2. **`MidiCommand::Send`** — `Vec<u8>` placeholder until `MidiMessage` is defined
3. **Ux engine inbox** — same routing path as other engines, or direct from shell?

Review the doc and answer these to unblock the interface sketch.

---
#3 arthurtd @ 2026-12-08T14:11:35Z
https://github.com/drumsandwires/mush/issues/134#issuecomment-7519624801

## Architecture doc updated — all open questions resolved

**Decisions recorded in \`docs/CLEANUP.md\`:**

1. Timeline access from File engine is a clone — no shared reference, no read lock
2. \`MidiCommand::Send\` stays \`Vec<u8>\` until \`MidiMessage\` lands in a dedicated PR
3. Ux engine receives \`UxCommand\` through the standard Conductor routing path
4. Transport engine is the single RT boundary — MIDI and Audio engines are not RT-elevated
5. \`Play\`, \`Stop\`, \`Seek\`, \`SetBpm\` are \`TransportCommand\` variants
6. CSP over Actor model — fixed topology, RT constraints, no framework needed

**\`command.rs\` updated** — \`TransportCommand\` added, \`Play\`/\`Stop\` removed from \`MidiCommand\` and \`AudioCommand\`.

**Next:** Engine interfaces (inbox/outbox types) defined in code — step 3 of the migration path.

---
#4 arthurtd @ 2026-12-11T02:49:36Z
https://github.com/drumsandwires/mush/issues/134#issuecomment-7608040670

## Current Work — Issue #134 Task List

### ✅ Done

1. **Module layout** — files moved to match proposed structure (\`audio/\`, \`midi/\`, \`transport/\`, \`ux/\`, \`file/\`)
2. **\`Command\` enum + per-engine command types** — \`TransportCommand\`, \`MidiCommand\`, \`AudioCommand\`, \`FileCommand\`, \`UxCommand\` defined in \`transport/command.rs\`
3. **\`handle_command\` thinned** — 27-line router, no logic, dispatches to \`cmd_*\` handlers
4. **\`ConductorState\`** — all handler-mutable state grouped into \`op: ConductorState\` on \`Conductor\`
5. **\`LegacyTransportCommand\` removed** — fully replaced by \`Command\` enum, re-exports cleaned up
6. **Tick bus rejected and documented** — CLEANUP.md updated with rationale, \`ArrayQueue\` confirmed as permanent RT boundary

---

### ⬜ Remaining

**Step 3 — Engine interfaces defined in code**
Add \`new(inbox, outbox)\` + \`async fn run()\` stubs to \`MidiEngine\`, \`AudioEngine\`, \`FileEngine\`. No logic moved yet. \`TransportState\` and \`Clock\` untouched.

**Step 4 — Timeline bus representation finalised**
Decide concrete type for the in-memory timeline. Currently \`Arc<RwLock<Vec<TimelineEvent<...>>>>\` on \`Conductor\`. Per CLEANUP.md decision: MIDI engine owns it, File engine gets a clone on request.

**Step 5 — RT boundary contract enforced by type**
Make the RT rules impossible to violate accidentally — newtype wrappers, marker traits, or module visibility to prevent non-RT-safe types crossing the boundary.

**Step 6 — Transport engine extracted**
Move \`cmd_transp_*\`, \`Clock\`, \`TransportState\`, \`start_clock()\` out of \`Conductor\` into a spawned \`TransportEngine\` task. This is the proof-of-concept extraction.

**Step 7 — MIDI engine extracted**
Move \`cmd_midi_*\`, \`handle_input_event\`, \`start_input\`, \`MidiEngineRt\`, \`ArrayQueue\` into a spawned \`MidiEngine\` task. Timeline ownership transfers here.

**Step 8 — Audio engine extracted**
Move \`cmd_audio_*\`, \`audio_rx\`, \`diag_queue\` into a spawned \`AudioEngine\` task.

**Step 9 — File engine extracted**
Move \`cmd_midi_load\`, \`cmd_midi_save\` into \`FileEngine\`. Receives cloned timeline snapshot from MIDI engine via message.

**Step 10 — Conductor reduced to topology manager**
\`Conductor\` holds only channel \`tx\` handles + \`subs\`. \`handle_command\` is a pure translation table. \`emit_all\` moves to \`UxEngine\`.

**Step 11 — Ux engine extracted**
Move subscriptions, \`emit_all\`, ZMQ fan-out into a spawned \`UxEngine\` task.

---
#5 arthurtd @ 2026-12-11T12:42:48Z
https://github.com/drumsandwires/mush/issues/134#issuecomment-7620793777

## Current Work — Issue #134 Task List

### ✅ Done

1. **Module layout** — files moved to match proposed structure (\`audio/\`, \`midi/\`, \`transport/\`, \`ux/\`, \`file/\`)
2. **\`Command\` enum + per-engine command types** — \`TransportCommand\`, \`MidiCommand\`, \`AudioCommand\`, \`FileCommand\`, \`UxCommand\` defined in \`transport/command.rs\`
3. **\`handle_command\` thinned** — 27-line router, no logic, dispatches to \`cmd_*\` handlers
4. **\`ConductorState\`** — all handler-mutable state grouped into \`op: ConductorState\` on \`Conductor\`
5. **\`LegacyTransportCommand\` removed** — fully replaced by \`Command\` enum, re-exports cleaned up
6. **Tick bus rejected and documented** — CLEANUP.md updated with rationale, \`ArrayQueue\` confirmed as permanent RT boundary

---

### ⬜ Remaining

**Step 3 — Engine interfaces defined in code**
Add \`new(inbox, outbox)\` + \`async fn run()\` stubs to \`MidiEngine\`, \`AudioEngine\`, \`FileEngine\`, \`TransportEngine\`. No logic moved yet. \`TransportState\` and \`Clock\` untouched.

**Step 4 — Timeline ownership confirmed**
Timeline moves to \`TransportEngine\` — it is the score the clock reads from. File engine receives a cloned snapshot on request. MIDI engine sends events to Transport via message rather than owning the timeline directly.

**Step 5 — RT boundary contract enforced by type**
Make the RT rules impossible to violate accidentally — newtype wrappers, marker traits, or module visibility to prevent non-RT-safe types crossing the boundary.

**Step 6 — Transport engine extracted**
Move \`cmd_transp_*\`, \`Clock\`, \`TransportState\`, \`timeline\`, \`start_clock()\` out of \`Conductor\` into a spawned \`TransportEngine\` task. This is the proof-of-concept extraction.

**Step 7 — MIDI engine extracted**
Move \`cmd_midi_*\`, \`handle_input_event\`, \`start_input\`, \`MidiEngineRt\`, \`ArrayQueue\` into a spawned \`MidiEngine\` task. MIDI engine sends recorded events to Transport engine via message.

**Step 8 — Audio engine extracted**
Move \`cmd_audio_*\`, \`audio_rx\`, \`diag_queue\` into a spawned \`AudioEngine\` task.

**Step 9 — File engine extracted**
Move \`cmd_midi_load\`, \`cmd_midi_save\` into \`FileEngine\`. Load populates the timeline via a message to Transport. Save receives a cloned timeline snapshot from Transport.

**Step 10 — Conductor reduced to topology manager**
\`Conductor\` holds only channel \`tx\` handles + \`subs\`. \`handle_command\` is a pure translation table. \`emit_all\` moves to \`UxEngine\`.

**Step 11 — Ux engine extracted**
Move subscriptions, \`emit_all\`, ZMQ fan-out into a spawned \`UxEngine\` task.
