# MidiEngine migration (#133 / #134)

Status: PAUSED at 56eef2e (TransportEngine extracted). No MidiEngine on this branch.

## Goals
1. Adding a command is cheap: one variant plus one handler in the owning actor.
   `Receive` (missing at v1.0) is the test case.
2. Lay the foundation for multi-track playback and record. Tracks are NOT built now,
   but nothing may make them hard to add later.

## Target ownership
| Owner           | Responsibility                                                              |
|-----------------|-----------------------------------------------------------------------------|
| MidiEngine      | Ports, connections, send, input capture, port selection. Publishes an input event stream. |
| TransportEngine | Clock, bpm, seek, timeline, QueueEvent.                                     |
| Record session  | Consumer of the input stream. Single-instance struct (later: map by TrackId). |
| Conductor       | Routes by domain and fans out updates. Holds no MIDI state.                 |

## Rules
- One owner per piece of state; no duplicated state between Conductor and engines.
- Actors communicate over channels. Only shared state: read-only atomics (e.g. playhead).
- Do not extend the Arc<RwLock<Vec<_>>> timeline pattern.
- Keep struct-variant commands and use `..` in match arms so a `track` field can be added later.
- is_recording should be derived from the record session, not a global flag.
- Every commit must pass `cargo check --workspace --all-targets`, not only mush-core tests.

## Findings (from code inspection)
- Only `queue_event` is genuinely transport-coupled (reads bpm, writes timeline).
- `Record` touches transport only via `is_recording` and `emit_transport_status`.
- Listen/Monitor/Receive need only the playhead atomic and port config.
- Outside transport/state.rs, only Conductor's old MIDI handlers read or write
  `config.midi_port` / `config.midi_input_port`, so MidiEngine can own port selection
  and those config fields can be deleted. (Verify with cargo check --workspace.)

## Lessons from the first attempt (why it was abandoned)
- Forwarding commands to MidiEngine before anything ran the engine or relayed its
  outbox made the 6 forwarded-command Conductor tests hang (they await a round trip).
- Rule: delete a Conductor test only in the commit that removes the code path it covers.
- The commit was never workspace-green, so nothing was validated against callers.

## Phases (each ends workspace-green)
0. Restore the workspace build (see issue: only mish builds at 56eef2e).
1. MidiEngine standalone: inbox + outbox, tested in isolation. Salvage from
   branch `wip/midi-engine-attempt` (engine.rs, csp_tests, resolve_port_name).
2. Lifecycle: Conductor holds the engine, run() spawns it, select! arm relays the
   outbox to emit_all. One end-to-end test (PortList) through Conductor.
3. Forward Command::Midi whole; move port/device commands, deleting handler, state
   and test together per group.
4. Input commands (Listen/Monitor/Receive), then Record as a stream consumer.
5. Remove duplicated state, including port fields in TransportState.config;
   move QueueEvent to TransportCommand.