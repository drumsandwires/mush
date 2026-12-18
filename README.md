<!-- README.md -->
[![CI](https://github.com/drumsandwires/mush/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/drumsandwires/mush/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org)

# mush

A collection of command-line tools and shells for working with MIDI and audio
data. Developed as part of the [Let's Get Rusty](https://letsgetrusty.com)
Rust Accelerator program.

Currently a diagnostic and debugging tool for use in other projects, with the
ambition of becoming a command-line digital audio workstation (DAW) one day.

There are three [`reedline`](https://github.com/nushell/reedline) based shells:
`mish` (MIDI), `mash` (audio) and `mush` (unified). The same functionality is
exposed as two [Nushell](https://www.nushell.sh/) plugins: `nu_plugin_midi`
and `nu_plugin_live_audio`.

Current development is focused on MIDI. Audio support is partial: device and
host enumeration and selection work, and playback and recording are not
implemented yet.

## Commands

- `version`: display version information.
- `port`: get or set the active device port.
- `ports`: enumerate available device ports.
- `load`: load file data.
- `play`: play loaded or recorded data.
- `record`: record live data.
- `save`: save recorded data.
- `stop`: stop playback or recording.
- `monitor`: monitor live data.
- `send`: send MIDI data.
- `receive`: receive MIDI data including SysEx.

Run `help` in a shell, or `help <command>` for details. In Nushell, add
`--help` to a plugin command.

## Prerequisites

- [Rust](https://rustup.rs/) stable, edition 2024 (MSRV not yet declared)
- [Nushell](https://www.nushell.sh/): plugin development and testing
- [FluidSynth](https://www.fluidsynth.org/): MIDI audio testing
- [cargo-nextest](https://nexte.st/): test runner
- [mask](https://github.com/jacobdeichert/mask): task runner
- [PlantUML](https://plantuml.com/): optional, for rendering diagrams locally

```sh
cargo install mask cargo-nextest
```

## Usage

Run a shell:

```sh
cargo run --bin mish   # MIDI
cargo run --bin mash   # audio
cargo run --bin mush   # unified
```

Build and register a Nushell plugin (Linux and macOS paths; on Windows use
the `.exe` name). Run the `plugin` commands inside Nushell:

```sh
cargo build --package nu_plugin_midi --release
plugin add target/release/nu_plugin_midi
plugin use nu_plugin_midi
```

Use `nu_plugin_live_audio` the same way. `plugin list` shows registered
plugins and their commands.

## Tasks

Common tasks are defined in [`DEVELOP.md`](./DEVELOP.md). Run `mask --help`
to list them, for example `mask build`, `mask test` and `mask pr-check`.

## Structure

- `crates/mush-core`: Conductor, engines, clock, ZMQ transport, live view
- `crates/mush-midi-codec`: MIDI message parser and formatter for the CLI
- `crates/mudld`: `.mudl` (KDL) codec
- `crates/mish-shell`, `mash-shell`, `mush-shell`: the three shells
- `crates/nu_plugin_midi`, `nu_plugin_live_audio`: Nushell plugins
- `crates/mush-tracing`: tracing setup, optional `tokio-console` feature
- `crates/log-alsa`: ALSA log handling (currently unused by `mush-core`)
- `testing/`: workspace integration tests
- `docs/`: design and supplementary documentation

See [`docs/DESIGN.md`](./docs/DESIGN.md) for the architecture and
[`docs/DECISIONS.md`](./docs/DECISIONS.md) for the decision log. Per-crate
dependencies are in each `Cargo.toml`.

## Plan

Focus is a usable MIDI shell and plugin.

| Milestone | Status | Goals |
|-----------|--------|-------|
| 1 | ✅ Complete | Workspace and core scaffold, enumerate devices |
| 2 | ✅ Complete | File commands in both frontends |
| 3 | ✅ Complete | Live MIDI device I/O: `monitor` |
| 4 | ✅ Complete | `send` and SysEx |
| 5 | 🔧 In progress | Full test, cleanup, remedial fixes, tracing and diagnostics |
| 6 | ⏳ Pending | Publish |

Detail: [`docs/PLAN.md`](./docs/PLAN.md).

## Documentation

| Document | Purpose |
|----------|---------|
| [`DESIGN.md`](./DESIGN.md) | Architecture, data flows, extension points |
| [`DECISIONS.md`](./DECISIONS.md) | Architecture decision log |
| [`STYLE.md`](./STYLE.md) | Coding and documentation conventions |
| [`CHANGES.md`](./CHANGES.md) | Changes per release and known issues |
| [`DEVELOP.md`](./DEVELOP.md) | Tools, versions and development procedures |
| [`BUILD.md`](./BUILD.md) | How to build |
| [`TEST.md`](./TEST.md) | How to test |
| [`RELEASE.md`](./RELEASE.md) | How to release |

## Active RFCs
<!-- auto-generated section -->
