# Live View

A full-screen terminal display of MIDI events and transport state, shown
during monitor, playback and recording. It lives in `mush-core::ux::live_view`
behind the `terminal` feature, which is independent of `reedline-shell`.
`mush_core::live_view` is a re-export shim that goes away with the other shims
(see DESIGN.md, Migration status, and #169).

## How it runs

Live View is a **client** of the engine. `run_live_view(&mut ZmqClient,
LiveViewConfig)` reads `EngineUpdate`s from the client's SUB socket and sends
one command when it exits. Because it only uses the wire protocol, it keeps
working unchanged when the engine becomes `mush-server`.

It runs a `tokio::select!` loop over two sources:

- `client.recv_update()`: engine updates
- a crossterm `EventStream`: key presses

If `recv_update` returns `None` or the key stream ends, the loop exits. On exit,
whatever key was used, the view sends `stop_command`.

### Updates used

| Update | Effect |
|--------|--------|
| `MidiUpdate::EventDispatched { channel, note, vel }` | Appends a `DisplayEvent` and redraws |
| `TransportUpdate::Status(TransportStatus)` | Replaces the header state and redraws |
| anything else | Ignored (`Some(_) => {}`, see #168) |

`UxUpdate::LiveViewStarted` and `LiveViewStopped` are not used by the view.
Which side emits them is unverified.

## Configuration

`LiveViewConfig`:

| Field | Meaning |
|-------|---------|
| `label` | Header text: port name, file name and so on |
| `direction` | `EventDirection::{In, Out, Both}`: which events to show and their colour |
| `initial_view` | Starting `View` |
| `stop_command` | Sent on exit, typically a transport stop. Currently typed `TransportCommand`, to become `Command` (#163) |
| `show_transport` | Show playing, recording and BPM in the header. `true` for play and record, `false` for monitor |

Colours: `In` is cyan and `Out` is yellow. `Both` shows incoming in cyan and
outgoing in yellow. Per-channel colours are post-v1.0.

## Views

`Tab` cycles through `View` in declaration order.

| View | Example row |
|------|-------------|
| `Raw` (default) | `90 3C 40  /  144 60 64` |
| `Symbolic` | `NoteOn C4 mf` |

Symbolic decodes the status nibble (`NoteOff`, `NoteOn`, `PolyAT`, `CC`,
`ProgramChg`, `ChanAT`, `PitchBend`), converts the note number to a name (60 is
`C4`) and maps velocity to a dynamic: 0 off, 1-31 pp, 32-47 p, 48-63 mp,
64-79 mf, 80-95 f, 96-111 ff, 112+ fff. It uses its own tables, not the codec
(#167).

`PianoRoll` and `Notation` are post-v1.0. Add each as a `View` variant, extend
`label` and `next`, and handle it in `render_event_row`.

## Keys

| Key | Action |
|-----|--------|
| Space, `q`, Esc, Ctrl-C | Exit |
| Tab | Next view |

Ctrl-C works as an ordinary key because raw mode is on. The module doc lists
only Space, `q` and Esc.

## Rendering

`render_screen` clears the screen and redraws everything on every event or key
press. The in-code rationale is that MIDI rates are under 1000 events per
second, so a diff-based renderer isn't needed at v1.0.

Layout, top to bottom:

1. Header bar (inverse video): label, transport state and BPM if
   `show_transport`, and key hints
2. View indicator
3. Rule
4. Column headers (they differ per view)
5. Rule
6. Event rows: the last `rows - 6` events, newest at the bottom, coloured by
   direction (`←` cyan, `→` yellow, `↔` green)
7. Status bar on the last row (inverse video): `N events`

Transport text: `● recording` if playing and recording, `▶ playing` if only
playing, `■ stopped` otherwise.

## Terminal handling

`TerminalGuard` is an RAII guard. Construction enables raw mode, enters the
alternate screen and hides the cursor. `Drop` shows the cursor, leaves the
alternate screen and disables raw mode, ignoring errors. The alternate screen
means the shell prompt, history and earlier output come back exactly.

- Normal exit, errors and `?` returns restore the terminal through `Drop`.
- A panic restores it only if the build unwinds. It does not with `panic = "abort"`.
- Signals other than Ctrl-C (for example SIGTERM) are not handled **(unverified)**.
- `run_live_view` returns `Err` only if the terminal can't enter raw mode or
  the alternate screen.

## Known problems

| Problem | Issue |
|---------|-------|
| Stop command is sent as a bare `TransportCommand`, but the server decodes `Command`, so the stop is probably lost | #163 |
| One undecodable or short update returns `None` and ends the session | #164 |
| `EventDispatched` loses the status byte and direction. Every event is shown as a note-on and in `Both` mode every event is labelled `In` | #165 |
| Record-only shows "stopped". `events` is unbounded. A zero-height terminal underflows `rows - 1`. Every event triggers a full redraw | #166 |
| Symbolic duplicates codec tables, and prints note and dynamic columns for CC, program change, aftertouch and pitch bend | #167 |
| `Some(_) => {}` is a wildcard on `EngineUpdate` | #168 |
| Lost updates (32-slot subscriber channels, engine `broadcast` rings) are invisible to the view | not filed (needs server-side loss reporting) |
| `recv_update` inside `select!`: cancel-safety depends on `tmq` **(unverified)** | not filed |

## Extending

- **New view:** see Views.
- **Different output target** (a status panel): implement `EngineSink`. Don't
  raise the `ReedlineSink` channel size.
- Match `EngineUpdate` and its sub-enums without wildcards (D24), so a new
  variant fails to compile here.

## Tests

Nothing seen so far covers the render path or the key loop. `View::next`,
`View::label`, the direction mapping and the symbolic decoder are pure and easy
to unit test. Rendering could take an output `Write` instead of calling
`stdout()` so it can be tested against a buffer.
