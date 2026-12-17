# mush — Style Conventions

## Scope
Conventions and behaviour rules for development on `mush`.
For project overview and architectural decisions see `DESIGN.md` and
`docs/CLEANUP.md`.

---

## Code Conventions

### Error handling
- No bare `unwrap` in production code
- Use `?` to propagate, `unwrap_or` / `unwrap_or_else` for handled defaults
- Use `expect("reason")` as the minimum where a panic is acceptable
- Infallible unwraps must have a comment explaining the invariant:
  `// SAFETY: channel is always open at this point`
- `unwrap` is permitted in test code
- RT contexts never allocate or panic. They report faults by pushing a
`DiagEvent` to `diag_queue`. A non-RT task drains the queue, then logs or
surfaces the fault. When the queue is full the oldest event is dropped.
- RT elevation fails silently — the system remains functional at normal priority

### RT rules (Transport engine thread only)
- No allocation — no `Vec`, `String`, `Box`
- No blocking — no mutex locks, no file I/O
- Channel sends use `try_send` — overruns are logged and dropped
- `crossbeam::ArrayQueue` for lock-free RT boundary transfer

### Matching command and update enums
- Do not use wildcard arms (`_ =>`) when matching `Command`, per-engine
  command enums, `EngineUpdate` or per-engine update enums. Name every variant,
  so adding a variant is a compile error in each place that must handle it.
- Where a variant is intentionally ignored, list it explicitly and say why.
- Optional enforcement: `#![warn(clippy::wildcard_enum_match_arm)]` on the
  engine, Conductor and `ux` modules only. It is a restriction lint, off by
  default, so expect some noise on the first run.

### Naming
- `cmd_` prefix for command handler methods
- `Engine` suffix for engine types
- Per-engine command types: `TransportCommand`, `MidiCommand`, `AudioCommand`,
  `FileCommand`, `UxCommand`

### TODOs
Managed by `snitch` (github.com/tsoding/snitch). Format:
```
// TODO: description
```

### Commit messages
```
type(scope): subject

Body — what and why, not how.

Refs #N
```

---

## Behaviour Rules

### Asking for files
Use `cliprs` to request file contents:
```fish
cliprs crates/mush-core/src/path/to/file.rs
```

### Before making changes
- Ask clarifying questions rather than assuming on ambiguous architecture decisions
- Confirm before committing or pushing
- Minimal diffs only — do not rewrite what isn't changing

### Updates
Give partial updates (the changed section with enough context to place it).
Give full files only on request.

### Shell commands
Use `fish` shell syntax, not `bash`.

### PR descriptions
Format: **What / Why / How / Hmm... / Nope**
- **What** — what changed
- **Why** — why it was needed
- **How** — implementation notes
- **Hmm...** — known rough edges or follow-on work
- **Nope** — explicit non-goals or things deliberately not done

### Issue comments and PR descriptions
Wrap in a markdown fence so they can be copy-pasted directly.

### Code examples
Fenced code blocks carry a `title=` attribute and repeat the file name as a
comment on the first line, because titles do not always render.
Markdown documents are always fenced. Intentionally broken code uses
`rust,compile_fail`.
