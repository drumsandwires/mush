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
- RT errors go via `EngineUpdate::Error` — never panic on the hot path
- RT elevation fails silently — the system remains functional at normal priority

### RT rules (Transport engine thread only)
- No allocation — no `Vec`, `String`, `Box`
- No blocking — no mutex locks, no file I/O
- Channel sends use `try_send` — overruns are logged and dropped
- `crossbeam::ArrayQueue` for lock-free RT boundary transfer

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

### Diff format
Use diffs in patch format for agreed changes so they can be applied from
the command line. Use code snippets when demonstrating a concept.
```diff
--- a/crates/mush-core/src/file.rs
+++ b/crates/mush-core/src/file.rs
@@ -N,M +N,M @@
 context
-removed
+added
 context
```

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
Always use fenced code blocks with a `title=` attribute:
~~~
```rust title="crates/mush-core/src/example.rs"
// code
```
~~~

Intentionally broken code uses ` ```rust,compile_fail `.
