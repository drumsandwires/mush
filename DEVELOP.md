# Develop

Tools, versions and procedures for developing mush. Executable tasks are in
the Tasks section at the end. Run them with `miso <task>` or
`mask --maskfile DEVELOP.md <task>`.

## Notes

### tokio-console

tokio-console provides a TUI debugger for async Rust tasks. Infrastructure
is in place, but task event display is parked pending an upstream release.

#### What is wired

- `.cargo/config.toml` sets `--cfg tokio_unstable` workspace-wide
- `mush-tracing` has a `tokio-console` feature that adds `ConsoleLayer`
  to the tracing-subscriber registry on a configurable port
- Each shell binary exposes `--tokio-console` and `--console-port` flags
- Plugins use `MUSH_CONSOLE` / `MUSH_CONSOLE_PORT` env vars
- The `build-console` and `run-console` tasks are in the Tasks section below

#### How to attach (when working)

```text
miso run-console mish 6669
miso tokio-console
```

#### Parked issue

`tokio-console` 0.1.14 requires `console-api` 0.9. No released version of
`console-subscriber` provides this. The latest release (0.3) ships
`console-api` 0.7. The workspace pins `console-subscriber` to git rev
`b59758e5a6effe3a9df3ec84a2f28d319d178234`, which provides `console-api`
0.9 and connects without protocol errors, but emits no task events.

Revisit when `console-subscriber` cuts a crates.io release that ships
`console-api` 0.9. Track at:
<https://github.com/tokio-rs/console/releases>

The git dependency also blocks `cargo publish` (milestone 6), so resolve this
or make the feature optional before publishing.

## Tasks

Run with `miso <task>` or `mask --maskfile DEVELOP.md <task>`.

## build

> Build all workspace crates

```sh
cargo build --workspace
```

## build-console

> Build all workspace crates with tokio-console instrumentation enabled. Requires: tokio-console CLI (cargo install tokio-console) Note: parked — TUI connects but shows no task events (see main.rs investigation notes)

```sh
cargo build --workspace --features mush-tracing/tokio-console
```

## run (shell)

> Run a shell binary — usage: mask run [mish|mash|mush]

```sh
cargo run --bin $shell
```

## run-console (shell) (port)

> Run a shell with tokio-console enabled — usage: mask run-console [mish|mash|mush] [port] Default port: 6669. Attach with: tokio-console <http://127.0.0.1>
    :<port>

```sh
cargo run --bin $shell --features mush-tracing/tokio-console -- --tokio-console --console-port ${port:-6669}
```

## test

> Run all tests (unit + integration)

```sh
cargo nextest run --package mish-midi-core --profile unit
cargo nextest run --package mash-audio-core --profile unit
cargo nextest run --package tests --profile ci
```

## buildest

> Build all workspace crates

```sh
cargo build --workspace --release && cargo nextest run --workspace
```

### test unit

> Run domain unit tests only (fast, parallel, no PTY)

```sh
cargo nextest run --package mish-midi-core --profile unit
cargo nextest run --package mash-audio-core --profile unit
```

### test integration

> Run PTY integration tests (sequential, requires built binaries)

```sh
cargo build --workspace
cargo nextest run --package tests --profile ci
```

### test shell (shell)

> Run mish integration tests only

```sh
cargo build --bin $shell
cargo nextest run --package $shell-tests --test ${shell}-tests --profile ci
```

### test plugin

> Check nu_plugin_midi binary exists and was built successfully

```sh
cargo build --package nu_plugin_midi
cargo nextest run --package mush-tests --test nu_plugin_midi_tests --profile ci
```

## ci

> Full CI pipeline — build, unit tests, integration tests

```sh
set -e
cargo build --workspace
cargo nextest run --package mish-midi-core --profile unit
cargo nextest run --package mash-audio-core --profile unit
cargo nextest run --package tests --profile ci
```

## clean

> Remove build artifacts

```sh
cargo clean
```

## check

> Run cargo check across the workspace (fast, no codegen)

```sh
cargo check --workspace
```

## clippy

> Run clippy lints across the workspace

```sh
cargo clippy --workspace -- -D warnings
```

## format

> Format all source files

```sh
cargo fmt --all
```

## format-check

> Check formatting without modifying files (useful in CI)

```sh
cargo fmt --all -- --check
```

## plug-add (plugin)

> Build, register and list `nu_plugin_midi` with nushell (release build)

```sh
set -e
cargo build --package nu_plugin_${plugin} --release
nu -c "plugin add target/release/nu_plugin_$plugin; plugin list | where name == $plugin"
```

## plug-rm (plugin)

> Build, register and list `nu_plugin_midi` with nushell (release build)

```sh
set -e
nu -c "do -i {plugin rm $plugin}; plugin list | where name == $plugin"
```

## plug-ls (plugin)

> Build, register and list `nu_plugin_midi` with nushell (release build)

```sh
set -e
nu -c "plugin list | where name == $plugin"
```

## plug-test (plugin)

> Build, register and list `nu_plugin_midi` with nushell (release build)

```sh
set -e
cargo build --package nu_plugin_${plugin} --release
nu -c "do -i {plugin rm $plugin}; plugin add target/release/nu_plugin_$plugin; plugin list | where name == $plugin"
```

## pr-check

```sh
echo Fmt...
cargo fmt --check
echo Clippy...
cargo clippy --workspace
echo Tests..
cargo nextest run --workspace
```

## fluidsynth

```sh
fluidsynth -a pulseaudio -m alsa_seq -o midi.autoconnect=1 /usr/share/sounds/sf2/default-GM.sf2
```

## tokio-console

```sh
tokio-console http://127.0.0.1:6669

```

## tokio-console-traced

```sh
tokio-console --log trace --log-dir . http://127.0.0.1:6669

```

## issues

> List open issues

```nu
gh issue list --state open --json number,title,labels,milestone | from json | select number title
```

## coverage

> Regenerate the TEST.md coverage matrix from the last nextest run

```sh
NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 cargo nextest run --workspace --release --message-format libtest-json > target/nextest-results.json
nu scripts/generate-matrix.nu
```
