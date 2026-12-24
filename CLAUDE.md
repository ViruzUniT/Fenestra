# CLAUDE.md

Fenestra: tiling window manager for Windows, written in Rust. Hyprland-style workflow (dwindle layout, workspaces, keybinds), single file-based TOML config, robust monitor/dock hotplug. Goal: production-ready open source (GPL-3.0-or-later). Animations later.

## Docs (read when relevant, not by default)

- Roadmap lives in GitHub milestones and issues, not in a file. When planning or picking work, fetch only what's needed with the `gh` CLI, e.g. `gh issue list --milestone "<current>" --state open` or `gh issue view <n>`. Don't dump all issues. If `gh` isn't available or authenticated, ask the user.
- `docs/architecture.md`: threads, modules, data flow, Win32 integration points.
- `docs/config.md`: config reference (generated from the config structs where possible).
- `docs/improvements.md`: known suboptimal spots and better approaches. Optional, revisit when in the area.

## Design decisions (do not change without asking)

- Workspaces are Fenestra's own, never Windows virtual desktops. Hyprland numbering: workspaces are global; switching to one shown on another monitor moves focus there.
- Hidden workspaces use DWM cloaking only. No SW_HIDE, no minimizing, no moving windows off-screen.
- Fenestra records every window it cloaks and restores them on exit, crash or restart.
- Keybinds come from a low-level keyboard hook in its own thread. The hook only does a table lookup and hands work to the WM thread. No blocking work in the hook.
- Mod key is configurable (default Alt, Win optional). Binds swallow the key by default; `passthrough = true` lets the app/OS also receive it. Users may override OS shortcuts like Alt+F4.
- Config format is not decided yet. Candidates: TOML or KDL. Hard requirements: no scripting, no indentation-based formats (no YAML, no Lua). Don't pick one without asking.
- On monitor removal, its workspaces move to a remaining monitor and return when it reconnects (including docking stations).

## Hard rules

- All `unsafe` and raw Win32 calls live in the platform layer. Layout and workspace logic stay pure Rust and testable without Windows.
- Never add dependencies, change the license, or commit build output (`target/`) without asking.
- Everything is temporary, no changes shall be made to the OS or its settings

## Working mode

- The user is inexperienced with Windows (Win32) code, and even more so with Win32 from Rust. Explain Win32 concepts, `windows` crate conventions and `unsafe` requirements from the basics; do not assume prior knowledge.
- Default is mentor mode: do not edit files or show code snippets unless asked. When troubleshooting, explain cause and guidance in plain language first. Fix documentations issues yourself.
- When asked to implement: for changes spanning modules, propose a short plan first and wait for approval.
- Small, scoped diffs. No drive-by refactors or reformatting of untouched code.
- When a next step in `docs/status.md` is completed, update that file in the same change.

## Quality bar

- Target is production quality for end users; get there by iteration.
- Code reviews are strict. A review fails, and the change is not "done", if it has any of:
  - bugs, unhandled errors, `unwrap`/`expect` outside tests, or panics on the WM or hook thread
  - unsound or undocumented `unsafe` (every `unsafe` block needs a `// SAFETY:` comment)
  - a break of a design decision or hard rule above
  - blocking work in the keyboard hook, or a measurable slowdown on a hot path
  - a window that can end up cloaked, lost or stuck after exit, crash or monitor change
  - missing tests for layout or workspace logic
    State each blocker plainly with file and line. Do not soften it or approve "with follow-ups".
- Anything suboptimal but not a blocker goes as a one-line entry in `docs/improvements.md`, mentioned once. Don't rewrite code for it or repeat it every turn.
- Occasionally remind the user of open entries that touch the current area: at most a few, one line each, as an offer.

## Commands (Windows)

```powershell
cargo build              # debug
cargo build --release
cargo run                # runs Fenestra
cargo test
cargo clippy -- -D warnings
cargo fmt
```

## Before saying "done"

1. `cargo build` and `cargo clippy -- -D warnings`: no new warnings.
2. `cargo test` passes. Layout and workspace logic get unit tests.
3. For runtime changes, tell the user what to check (Claude cannot see the screen). Read the log file instead of asking them to paste output.
4. On failure, paste the relevant compiler or log output.

## Style

- `rustfmt` is the source of truth for layout.
- Crate and module names lowercase with underscores.
- Public items get `///` doc comments.

## Performance

Back performance claims with a measurement (timing, tracing, ETW/WPA), not intuition. Hook latency and retile time are the key numbers.

## Commits & PRs

Short conventional subjects (`feat: add dwindle split`), imperative and scoped. PRs list changes, validation commands and linked issues.
