# Fenestra code style

This file is the source of truth for how Fenestra code is written. If the code and this file disagree, fix one of them in the same PR.
Tooling (rustfmt, clippy, CI) enforces most of it. The rest is checked in review.

## 1. Toolchain and formatting

- **Edition 2024**, stable Rust. Pin the exact version in `rust-toolchain.toml` and bump it on purpose in its own PR.
  _Why:_ everyone, including CI, gets the same compiler, so a new clippy lint can't randomly break a build.
- **`cargo fmt` decides layout.** No hand-formatting, no style arguments in review. Use the default `rustfmt` settings; only add a `rustfmt.toml` option if the whole team agrees.
- **CI must pass:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. A PR with warnings does not merge.

## 2. Lints

Set lints once for the whole workspace in the root `Cargo.toml`, and have each crate use `[lints] workspace = true`:

- Silencing a lint needs `#[expect(clippy::lint_name, reason = "...")]` on the smallest possible item. Never `#![allow(...)]` on a whole crate or module.
  _Why:_ `expect` (unlike `allow`) warns when the lint no longer fires, so stale exceptions get cleaned up, and the `reason` explains it to the next reader.
- Tests may use `unwrap`/`expect`: put `#[cfg(test)]` modules under `#[expect(clippy::unwrap_used, clippy::expect_used)]` or allow them in `clippy.toml` with `allow-unwrap-in-tests = true` and `allow-expect-in-tests = true`.

## 3. Workspace and module layout

```
crates/
  fenestra-core/      # pure Rust: layout tree, workspaces, focus, bind table, config model. No Win32.
  fenestra-platform/  # all Win32: hooks, windows, monitors, cloaking, DPI. The only crate with `unsafe`.
  fenestra/           # the binary: wires threads together, logging setup, CLI, startup/shutdown.
docs/
```

- **Dependencies only flow downward:** `fenestra` → `fenestra-platform` → `fenestra-core`. `fenestra-core` never depends on Windows APIs and must compile and test on any OS.
  _Why:_ layout and workspace logic is the hardest code to get right. Keeping it pure means it runs in fast unit tests without real windows.
- `fenestra-core` has `#![forbid(unsafe_code)]` at its crate root.
- One concept per module. Use `foo.rs` + `foo/` folder (not `foo/mod.rs`).
- Keep things private by default. Use `pub(crate)` for crate-internal sharing, `pub` only for what another crate actually uses.
  _Why:_ the smaller the public surface, the more you can change without breaking other crates.
- New crates and new dependencies need the maintainer's OK first. Prefer the standard library when it does the job.

## 4. Naming

Follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html):

| Thing                         | Style                  | Example                               |
| ----------------------------- | ---------------------- | ------------------------------------- |
| Crates, modules, files        | `snake_case`           | `fenestra_core`, `dwindle.rs`         |
| Types, traits, enum variants  | `UpperCamelCase`       | `WorkspaceId`, `SplitDir::Horizontal` |
| Functions, methods, variables | `snake_case`           | `move_to_workspace`                   |
| Constants, statics            | `SCREAMING_SNAKE_CASE` | `MAX_WORKSPACES`                      |
| Acronyms                      | one word               | `Dpi`, `Hwnd`, not `DPI`, `HWND`      |

- Conversions: `as_*` is cheap and borrowed, `to_*` is costly or copies, `into_*` consumes `self`.
- Getters have no `get_` prefix: `window.rect()`, not `window.get_rect()`.
- Booleans read as questions: `is_floating`, `has_focus`.
- Win32 names (`HWND`, `SetWindowPos`) appear only inside `fenestra-platform`. Above it, use Fenestra's own types (`WindowId`, `Rect`, `MonitorId`).

## 5. Types

- **Newtypes for IDs and units.** `struct WorkspaceId(u8)`, `struct WindowId(isize)`, not bare integers.
  _Why:_ the compiler stops you passing a workspace number where a monitor index was expected.
- **Geometry is in physical pixels**, in one `Rect { x, y, w, h }` type with `i32` fields. Fenestra runs as Per-Monitor DPI Aware v2. Any logical/scaled value must say so in its name (`gap_logical`) and be converted at one place.
  _Why:_ mixed DPI setups and docks are a core feature. Mixing scaled and unscaled numbers is the classic bug there.
- Prefer `enum` over `bool` parameters: `split(SplitDir::Vertical)`, not `split(true)`.
- Derive `Debug` on every type. Derive `Clone, Copy, PartialEq, Eq, Hash` on small ID types.

## 6. Ownership, lifetimes and async

- **Long-lived state owns its data.** Structs that live for the whole program (`WindowManager`, `Workspace`, the layout tree) store owned values (`String`, `Vec`, IDs), not references.
  _Why:_ a reference inside a struct needs a lifetime parameter (`struct Foo<'a>`), which then spreads to everything that holds a `Foo`. Owned data avoids that entirely. Short-lived borrows in function arguments (`&Window`, `&str`) are fine and preferred.
- **Refer to other objects by ID, not by reference.** The layout tree stores `WindowId`s; the window data lives in one `HashMap<WindowId, Window>`.
  _Why:_ this sidesteps most borrow-checker fights and also matches reality: a window can vanish at any time, and an ID lookup that returns `None` handles that cleanly.
- Function-level lifetimes are OK when the compiler asks for them, but if you're adding `'a` to a struct, stop and ask whether it should own the data instead.
- **No async.** Fenestra is driven by the Win32 message loop and a few dedicated threads. Don't add `tokio` or `async fn`.
  _Why:_ Win32 hooks and window messages are tied to specific OS threads, which doesn't fit an async runtime. Plain threads and channels are simpler and faster here.

## 7. Threads and the keyboard hook

- Threads: **hook thread** (low-level keyboard hook + its message loop), **WM thread** (owns all state, does all layout and Win32 window calls), plus whatever `tracing-appender` uses for writing logs.
- Threads talk through `std::sync::mpsc` channels carrying an `enum Event`. State is owned by the WM thread; no `Arc<Mutex<State>>` shared across threads.
  _Why:_ one owner means no locks, no deadlocks, and no "who changed this?" debugging.
- **The hook callback does only:** read the key, look up the bind table, send an event, return swallow/pass. No allocation, no locks, no I/O, no logging above `trace`.
  _Why:_ every keypress on the system goes through the hook. If it's slow, typing lags, and if it's slow too often, Windows silently removes the hook.
- **Never panic inside a Win32 callback.** A panic there aborts the whole process. Keep callbacks tiny and push real work to the WM thread.

## 8. Errors

- Fallible functions return `Result`. Each crate defines its error type with `thiserror` (one `enum Error` per module or crate, as needed). The binary may use `anyhow` in `main` and startup code only.
  _Why:_ typed errors let the WM decide what to do (retry, skip a window, show a config error). `anyhow` is fine at the top where we only report.
- **No `unwrap`, `expect`, `panic!`, `unreachable!` or `todo!` outside tests.** Use `?`, `let else`, `if let`, or `.ok_or(...)`. Indexing with `[]` that can go out of bounds counts too; use `.get()`.
  _Why:_ a panic in a window manager can leave windows cloaked or the keyboard hook dead. Users then lose windows.
- **Foreign windows can disappear at any moment.** A failed Win32 call on another app's window is normal, not a bug: log at `debug`, drop the window from state, move on.
- Error messages: lowercase, no trailing period, say what failed and with what (`"failed to cloak window {id:?}"`). The name "Fenestra" stays capitalized even at the start (`"Fenestra is already running"`), see §12. Add context with `.map_err` instead of losing the original error.
- Config errors are user-facing: they name the file, line, key and what's expected, and never crash Fenestra. On a bad reload, keep running with the previous config.

## 9. Unsafe and Win32 FFI

- `unsafe` lives only in `fenestra-platform`. Win32 bindings come from Microsoft's `windows` crate.
- **Every `unsafe` block has a `// SAFETY:` comment** directly above it explaining why the call is sound (valid handle, correct buffer size, right thread, etc.). Every `unsafe fn` has a `# Safety` doc section listing what the caller must guarantee.
- Keep `unsafe` blocks as small as possible: one FFI call each. Do the safe work outside.
- Wrap each Win32 concept in a safe API: `fn cloak(id: WindowId) -> Result<()>`, not raw `HWND` handling at the call site.
- Resources that need cleanup (hooks, handles, DC, COM objects) are wrapped in a type with `Drop`.
  _Why:_ `Drop` runs on every exit path, including `?` early returns, so nothing leaks.
- Undocumented APIs (the cloaking interface) are isolated in one module, with the IDs and a comment on where they came from and which Windows builds were verified. Check them at startup and fail with a clear message.

```rust
// SAFETY: `hwnd` comes from a live WindowId owned by the WM thread, and
// `cloak` is a valid BOOL on the stack for the duration of the call.
let hr = unsafe { set_cloak(hwnd, cloak) };
```

## 10. Logging (`tracing`)

- Use `tracing`, `tracing-subscriber` and `tracing-appender` (daily rotation, non-blocking writer). No `println!`/`eprintln!` outside the CLI.
- Levels:
  - `error`: Fenestra can't do what the user asked (hook failed to install, config unreadable).
  - `warn`: something went wrong but we recovered (window refused to move, cloak check failed and was retried).
  - `info`: lifecycle (startup, shutdown, config reload, monitor added/removed). Keep it quiet: a normal day should be a few dozen lines.
  - `debug`: per-window decisions (managed/ignored, layout applied).
  - `trace`: per-event and per-keypress detail.
- Use structured fields, not string formatting: `info!(monitor = ?id, dpi, "monitor added")`.
- Use `#[instrument]` or spans around retile, workspace switch and hotplug handling, so timings show up in logs.
- **Window titles and process paths only at `debug` or `trace`.** _Why:_ titles can contain private information (emails, document names), and users attach `info` logs to bug reports.

## 11. Tests

- `fenestra-core` logic gets unit tests: every layout operation (insert, remove, swap, resize), workspace switching and monitor migration. A bug fix comes with a test that fails without it.
- Unit tests go in `src/tests/<module>.rs` of the same crate, declared from `src/tests.rs`, which `lib.rs` includes as `#[cfg(test)] mod tests;`. Items they need are `pub(crate)`, never `pub` just for tests. Tests of only the public API go in `crates/<crate>/tests/`.
- Test names describe the behavior: `removing_last_window_leaves_empty_workspace`, not `test_remove`.
- Tests don't touch real windows or monitors. Platform code that can't be unit tested gets a written manual check in the PR (what to do, what should happen).
- Tests must be deterministic: no sleeps, no real clocks, no reliance on `HashMap` order.

## 12. Documentation and comments

- Every `pub` item has a `///` doc comment: one-line summary first, then details. Every module starts with `//!` saying what it's for.
- Comments explain **why**, not what. The code already says what.
- **"Fenestra" always starts with a capital F** in prose: docs, comments, log and error messages, UI text. Identifiers follow their own naming rules (`fenestra_core`, `FENESTRA_LOG_DIR`, `fenestra.log`).
- Config structs' doc comments are the config reference. Write them for users: what the option does, default value, example.
- `TODO` comments need an issue number: `// TODO(#42): handle rotated monitors`.
- Larger design stays in `docs/architecture.md`, not in comments.

## 13. Performance

- No allocation, locking or logging on hot paths (keyboard hook, per-event handlers) unless measured as harmless.
- Batch window moves in a retile (`BeginDeferWindowPos`/`DeferWindowPos`) instead of moving windows one by one.
- Back performance claims with a measurement (tracing spans, ETW/WPA), not intuition. Hook latency and retile time are the key numbers.
- Clarity first everywhere else. Don't micro-optimize code that isn't hot.

## 14. Commits, branches and PRs

- **Conventional Commits**, imperative, lowercase, no period, max ~72 chars:
  `feat(layout): add dwindle split ratio`, `fix(hotplug): restore workspaces after dock reconnect`.
  Types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `ci`, `chore`.
  Scopes: `layout`, `workspace`, `hook`, `config`, `hotplug`, `cloak`, `platform`, `log`.
- Branches: `<type>/<short-name>`, e.g. `feat/dwindle-resize`.
- One logical change per PR. No drive-by refactors or reformatting of untouched code.
- PR description: what changed, how it was validated (commands run, manual checks on Windows), and `Closes #<issue>`.

## 15. Review blockers

A PR does not merge if it has any of these:

- `unwrap`/`expect`/panics outside tests, or any panic path on the WM or hook thread
- `unsafe` without a `// SAFETY:` comment, or `unsafe` outside `fenestra-platform`
- Win32 types or calls in `fenestra-core`
- blocking work in the keyboard hook
- a path where a window can stay cloaked, lost or stuck after exit, crash or monitor change
- new layout or workspace logic without tests
- new dependencies that weren't agreed on
- clippy warnings, failing tests or unformatted code
