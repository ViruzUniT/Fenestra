# Improvements

- crates/fenestra/Cargo.toml: `tracing-appender`/`tracing-subscriber` pinned per crate → move to `[workspace.dependencies]` like `tracing`
- crates/fenestra/src/main.rs: an error from `init_log` goes to stderr, which is invisible once the binary has no console → also show it via a message box or a fallback log location
- crates/fenestra/src/logging.rs: `with_file`/`with_line_number` print full `crates\...` paths on every line → consider only at debug level or shorter paths once logs get busy
- tests/test.rs: at the workspace root with no package, so Cargo never compiles it → delete, or move to `crates/<crate>/tests/`
- crates/fenestra-platform/src/lib.rs: crate doc "All the Windows shit goes in here" → describe the crate's purpose (public OSS repo)
- repo: Git LF→CRLF warnings on `Cargo.lock`/`Cargo.toml` → add `.gitattributes` with `* text=auto eol=lf`
