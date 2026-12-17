<!-- docs/DECISIONS.md -->
# Decisions

Architecture decisions for mush (issue #134). Each is also an RFC in `rfc/`,
or should link to one **(RFC numbers not yet assigned)**.

Status values:

- **Settled**: agreed.
- **Settled, not implemented**: agreed, code still differs.
- **Provisional**: agreed, with conditions.
- **Proposed**: not yet agreed.

| # | Decision | Status | Tracked in | Notes |
|---|----------|--------|------------|-------|
| D1 | The timeline is shared by clone only. No `RwLock` read by other engines. | Settled, not implemented | #170 | `ClockArgs` still holds `Arc<RwLock<..>>` |
| D2 | `MidiCommand::Send` stays `Vec<u8>` until a message type exists. Check whether the `mush-midi-codec` type can serve first. | Settled | | |
| D3 | `UxCommand` routes through the Conductor. | Settled | | |
| D4 | The Transport engine owns the clock and the cpal stream. | Settled | | Amended by D9 |
| D5 | `Play`, `Stop`, `Seek`, `SetBpm` are `TransportCommand`. | Settled | | Implemented |
| D6 | CSP with a fixed topology. No actor framework. | Settled | | |
| D7 | Transport owns the timeline. MIDI and File send it messages. | Settled, not implemented | #170 | |
| D8 | No tick bus. The Clock feeds output through an `RtQueue`. | Settled | | Fix the stale `TransportCommand` doc comment |
| D9 | RT contexts are the Clock callback and the MIDI output thread. The MIDI engine task is non-RT. | Settled | | |
| D10 | The RT callback takes no lock. Transport pre-fills an `RtQueue`, or the RT side owns a private copy. | Settled, not implemented | #170 | `DiagEvent::TimelineLockMissed` becomes unreachable and is deleted |
| D11 | `EventDispatched` carries direction and raw bytes (with length), not `channel`/`note`/`vel`. | Settled, not implemented | #165 | `handle_input_event` discards the status byte. Wire change, so before v1.0 |
| D12 | RT faults go through the existing `diag_queue` of `DiagEvent`. No `TransportUpdate::Error`. | Settled | #172 | Drain is in the Conductor and moves at step 10. Rate-limit drop variants. Confirm `DiagEvent` is `Copy` |
| D13 | Engine constructor convention: `create(...)` returns `(engine, command_sender, update_sender)`. | Settled | | |
| D14 | One `broadcast` outbox per engine. Ux subscribes to all and handles `Lagged`. | Settled | | |
| D15 | Port and device selection moves from `TransportConfig` to the owning engine. | Settled, not implemented | | Fixes #80 |
| D16 | Ux owns the subscriber list, `emit_all` and the ZMQ publish. | Provisional | | Conditions below |
| D17 | `Record` is independent of `Play` and must work during playback. The `is_recording` invariant is dropped. | Settled | #166 | Live view shows record-only as "stopped". Overdub semantics are post-v1.0. Timestamp against the playhead |
| D18 | `Record` and `SetAutosavePath` stay in `MidiCommand`. Audio `Record` is post-v1.0. | Settled | | |
| D19 | The envelope carries `version: u8` and `request_id: Option<u64>`. Correlation is post-v1.0. | Settled, not implemented | #173 | Same pre-v1.0 window as D11 |
| D20 | `RtSafe` becomes a sealed, non-`unsafe` trait requiring `Copy`, and bounds `RtQueue` and `RtSender`. | Settled, not implemented | #171 | |
| D21 | The timeline snapshot carries `ticks_per_beat` and the tempo map. | Settled, not implemented | | |
| D22 | Effects, atomic multi-engine reconfiguration, overdub, correlation and the server split are post-v1.0. | Settled | | |
| D23 | Wire format is MessagePack default config. Append-only variants, fixed field order, decode failures logged. | Settled | #164, #163 | Verified against rmp-serde docs. Decode failures are silent today (#164). `send_command` sends a bare `TransportCommand` (#163) |
| D24 | No wildcard arms when matching command or update enums. | Proposed | #168 | Enforce with `clippy::wildcard_enum_match_arm` on engine, Conductor and ux modules. `live_view.rs` violates it |
| D25 | Adding a command to an existing engine is the primary extension path. | Settled | | See DESIGN.md. Step 3 is in `conductor.rs` until extraction |
| D26 | v1.0 transport semantics (single-track): `Play` resumes from the current position. `Stop` halts and keeps the position. Load installs the new timeline, stops playback and resets to 0 via `seek(0, &timeline)`. Pause, rewind, fast-forward, go-to-start and go-to-end are v1.0+. | Settled, not implemented | #82 | `Seek(0)` covers rewind at v1.0. Do the reset in Transport when it installs the timeline (D7). Until then, at the load site in the Conductor |

## Cleanup not tied to a decision

| Item | Tracked in |
|------|------------|
| Remove `LegacyTransportCommand` and duplicate `lib.rs` re-exports | #169 |
| Symbolic live view duplicates codec tables | #167 |
| Transport engine emits no updates, `unwrap`s, BPM validation | #172 |
| Clock position not reset on file load | #82 (comment needed: `play` and `stop` define no playhead behaviour) |
| Active MIDI port not persisted | #80 |

## D16 conditions

1. Registration needs a payload. `Conductor::subscribe` stays a thin
   synchronous forwarder that sends the sender half to Ux in a non-serialisable
   message. The wire `UxCommand::Subscribe` remains for ZMQ clients.
2. Shutdown: Ux ends its loop when it has no subscribers and ZMQ is idle. The
   Conductor then stops the other engines. Today shutdown is triggered in
   `emit_all` when the last subscription closes.
3. Ux handles `RecvError::Lagged` per engine receiver. Subscriber channel size
   (32) becomes configurable.

Pending: impact on the Conductor (`subs` and `emit_all` are there today).

## Open questions

- Is `DiagEvent` `Copy`, and what does the drain do with each variant?
- Can the codec's message type replace a new `MidiMessage` (D2)?
- Which crates call `Conductor::subscribe`?
- What is the clone cost of the timeline? (D1, unmeasured)
- Lost-update reporting: the view cannot see `Lagged`. Needs server-side
  loss reporting (not filed).
- Cancel-safety of `recv_update` inside `select!` (depends on `tmq`, unverified).
