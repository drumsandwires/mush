# Checkpoint: CI phase complete, resuming #153 / MidiEngine

Date: [fill in]
Repo: mush workspace (crates: mush-core, mush-shell, mish-shell, mash-shell,
mudld, mush-tracing, mush-midi-codec, log-alsa, nu_plugin_midi,
nu_plugin_live_audio, testing/)

## State

- CI on Ubuntu and macOS: build, fmt, clippy (-D warnings) and nextest all
  green, no continue-on-error on those steps.
- PR merged into `develop`: [yes/no, confirm]
- `refactor/extract_transport_engine`: [rebased onto develop? confirm]
- Required checks: only `build + test (ubuntu-latest)`. macOS is optional
  because hosted runners are contended and often queue past the timeout.
  Windows is not required.

## Changes made during the CI phase

- log-alsa: `alsa-sys` moved to `[target.'cfg(target_os = "linux")'.dependencies]`,
  `#![cfg(target_os = "linux")]` in lib.rs, build.rs returns early when
  `CARGO_CFG_TARGET_OS != "linux"`. Edition 2024 fixes: `unsafe extern "C"`,
  `#[unsafe(no_mangle)]`.
- mush-shell and mash-shell: removed the over-gated
  `#[cfg(target_os = "linux")]` on `use mush_core::shell::Shell;`.
- Clippy: fixed unused lifetime (mudld kdl_to_midi.rs), added type aliases
  (`LoadedMudl`, `TestRig`), added `#[allow]` with TODOs on
  `Conductor::new` (type_complexity), `version::long` (too_many_arguments),
  `Subscription::send` (result_unit_err). cargo fmt applied in its own commit.
- Nextest `ci` profile in `.config/nextest.toml` uses a `default-filter` that
  excludes 11 untriaged tests (see Deferred work).
- Shell integration tests use a hard-coded `target/debug/mish` path (stopgap).

## Deferred work (needs issues; replace `#<issue>` TODOs)

1. MidiBackend trait (MidirBackend + MockBackend) as part of MidiEngine
   phase 1. Reason: ubuntu-latest (kernel 7.0.0-1020-azure) has no snd-seq,
   no snd-virmidi, no /dev/snd/. Then: un-ignore `needs ALSA` tests, remove
   the nextest default-filter, replace unwrap on MidiInput::new /
   MidiOutput::new with error values.
2. The 11 tests excluded in the ci profile (untriaged, causes unconfirmed):
   - conductor::tests::midi_devices_emits_port_list
   - conductor::tests::receive_command_sets_input_mode
   - test_nu_midi_* (port_set_in_ok, port_set_out_ok,
     port_set_invalid_does_not_clear_port, ports_records_have_expected_columns,
     ports_returns_list)
   - test_nu_pipeline_list_midi_play, test_nu_pipeline_open_midi_play
     (0.00s failure: possibly a missing binary or plugin path, not ALSA)
   - test_mi_port_set_invalid_err, test_mu_port_set_invalid_err
     (possibly an error-text change, not ALSA)
3. Local 312 tests vs CI 291: 11 explained by the filter, about 10 unexplained.
   Diff `cargo nextest list --profile default` against `--profile ci`.
4. Hard-coded `target/debug` paths in tests: replace with
   `CARGO_BIN_EXE_<name>` (same package) or `assert_cmd` `cargo_bin` /
   a current_exe() lookup (other packages), plus `cargo build --workspace`
   before nextest in CI. Check the cargo_bin API in your locked assert_cmd.
5. Deferred API cleanups: Conductor::new tuple return, version::long
   (9 args, bundle into BuildInfo), Subscription::send Result<(), ()>.
6. Manifest warnings (unused deps): midir, wmidi (workspace), enum-iterator,
   log-alsa and shadow-rs in mush-core. Check linker-only use and build.rs
   use before removing. DESIGN.md lists midir, wmidi, shadow-rs as used, so
   verify. Status: [resolved/open, confirm].
7. Windows support: decide supported or not.
8. Post-v1.0 tests: 9.2.7 ZMQ inproc roundtrip (shared context, unique
   endpoint, recv under timeout), 9.2.9 MUDL validation (fixture dir with
   valid/ and invalid/, assert error kinds).
9. 9.2.10 tokio-console CI check: the feature `tokio-console` lives in
   mush-tracing (`dep:console-subscriber`, git dep pinned at rev b59758e).
   Plan: separate job with RUSTFLAGS="--cfg tokio_unstable" running
   `cargo check --locked` on the binary crates, after confirming feature
   forwarding through mush-core and the shells, and tokio's `tracing`
   feature at that rev. Don't set the flag in the main workflow env.
   Document why the git rev is pinned.

## Optional infrastructure

- docs/ci-mac-mini-runner.md: setup doc for a self-hosted macOS runner on the
  old mac mini. Not yet set up. Never use on a public repo with fork PRs.

## Cleanup checklist

- Delete midi-experiment.yml and branch experiment/ci-virmidi if present.
- `grep -rn "TODO(#<" crates/ .github/ .config/` and fill in issue numbers.
- Add README badges now that the workflow is on develop.
- `grep -rn 'ignore = "needs ALSA' crates/ testing/` lists ignored tests.

## DESIGN.md and diagrams: known stale or missing

Treat DESIGN.md (7 parts) and the three .puml files as the
pre-`TransportEngine` baseline. Verified only against what was pasted, not
against the code.

DESIGN.md:
- Key Abstractions: no `TransportEngine`; `Conductor` and `MidiEngine` rows are
  pre-extraction; `TransportCommand` list lacks `Record`; `EngineUpdate` lists
  Audio/Midi only (code also has Transport / `TransportUpdate`);
  no `MidiBackend`, no `MidiInputHandle`.
- Data Flows: command path step 6 predates TransportEngine; no port
  enumeration / MidiPortSet flow.
- Crate Map: missing `mush-tracing`, `log-alsa` (Linux-only now).
- External Dependencies: missing `console-subscriber` (git-pinned), `log-alsa`,
  `alsa-sys`.
- v1.0/Post-v1.0: `tcp://5252` / `tcp://5253` need a host
  (e.g. tcp://127.0.0.1:5252). "No other code changes required" is optimistic
  (inproc needs a shared ZMQ context; address config needed).
- Platforms: Linux and macOS in CI; Windows undecided. Not stated in the doc.
- `is_recording` / `is_playing` invariant spans two atomics; write order not
  documented.
- Live view is behind `terminal` / `reedline-shell`; check CI lints those
  features (`cargo clippy -p mush-core --no-default-features` and
  `--all-features`).
- `EventDispatched` carries channel only; live view reconstructs status as
  `0x90 | channel`, wrong for non-NoteOn. Consider promoting the fix from
  post-v1.0, since it affects what MockBackend input tests can assert.
- Known constraints: ALSA stderr suppression via `libc` fd redirect (#36, #62)
  vs the `log-alsa` crate: settle which is current. Port persistence #80,
  clock reset on file load #82.
- `tests` row says assert_cmd / try_cmd, but current tests use a hard-coded path.

Diagrams:
- mush_architecture.puml (complete): RT path MERT -> midir is where
  MidiOutConn::send would run (SCHED_FIFO). Missing: input path (midir callback
  -> input_tx -> Conductor), TransportEngine, MidiBackend, TransportUpdate,
  is_recording, live view client, port enumeration. Fix tcp:// addresses in the
  bottom note. `note bottom` has no target; check by rendering.
- mush_data_flow.puml (complete): near-duplicate of the architecture diagram.
  Conflict: CODEC -> COND directly, whereas the doc and architecture diagram
  route CODEC -> ZmqClient -> ZmqTransport -> Conductor. Missing the same items
  plus the Monitor / Live View input path.
- mush_crate_map.puml (complete): missing mush-tracing, log-alsa (Linux-only),
  tests; MidiEngine and MidiEngineRt merged into one node; no TransportEngine
  or MidiBackend; invalid tcp:// note. Dependency direction mush-core -> mudld
  must stay one-way.
- Update diagrams after the extraction and MidiEngine design settle, not before.

## Design decisions to carry into #153 / MidiEngine epic

- Backend trait: use the real `InputEvent` and `input_tx` (mpsc), not a
  made-up input type. Enumeration (`MidiDevices`, `MidiPortSet`) goes through
  `list_*`. The midir callback runs on a non-async thread, so the sender must
  be usable from there (check `blocking_send` vs unbounded).
- RT send: `MidiOutConn::send` runs on the SCHED_FIFO thread. Check that
  midir's send fits "no allocations, no locks"; a mock is fine for tests.
- ALSA noise suppression belongs inside `MidirBackend`, not the engine.
- MockBackend input should drive the same `input_tx` path so monitor and live
  view tests run without hardware.
- The backlog flush in `handle_monitor` has a 2 s timeout; a mock that replies
  immediately avoids timing issues in tests.

## Documents to bring to the next chat

- This checkpoint
- DESIGN.md (all 7 parts) and the three .puml sources as text
- #153 description and current `cargo build --workspace` errors
- `MidiInputHandle`, `InputEvent`, and the midir call sites in conductor.rs

## Next

Resume #153 (workspace build after TransportEngine extraction), then the
MidiEngine epic.
