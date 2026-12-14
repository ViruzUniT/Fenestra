# Improvements

- crates/fenestra/Cargo.toml: `tracing-appender`/`tracing-subscriber` pinned per crate → move to `[workspace.dependencies]` like `tracing`
- crates/fenestra/src/main.rs: an error from `init_log` goes to stderr, which is invisible once the binary has no console → also show it via a message box or a fallback log location
- crates/fenestra/src/logging.rs: `with_file`/`with_line_number` print full `crates\...` paths on every line → consider only at debug level or shorter paths once logs get busy
- tests/test.rs: at the workspace root with no package, so Cargo never compiles it → delete, or move to `crates/<crate>/tests/`
- repo: Git LF→CRLF warnings on `Cargo.lock`/`Cargo.toml` → add `.gitattributes` with `* text=auto eol=lf`
- crates/fenestra/src/logging.rs: first run prints "Error reading the log directory/files … os error 3" to stderr because the folder doesn't exist yet when old files are pruned → `create_dir_all` the log dir before building the appender
- crates/fenestra/src/logging.rs: `FENESTRA_LOG_DIR` is undocumented and a relative value resolves against the current folder → document it with the other settings and reject or resolve relative paths
- crates/fenestra/src/logging.rs: `Err(_)` on `FENESTRA_LOG_DIR` also swallows a set-but-non-Unicode value and silently uses the default → fall back only on `VarError::NotPresent`
- crates/fenestra/src/logging.rs: level parsed as `Level`, which can't express "off" → parse a `LevelFilter` instead
- crates/fenestra/src/main.rs: the panic hook logs through the non-blocking writer, so the panic line is lost if the process aborts before the writer thread flushes (e.g. a panic inside a Win32 callback) → in the hook, also write the message synchronously to the log file or a crash file
- crates/fenestra/src/logging.rs: `mut invalid_log_lvl` flag set inside a closure → keep the parse `Result` and decide after `try_init`
- crates/fenestra/src/logging.rs: errors are `format!`-ed into strings inside `Box<dyn Error>`, losing the source error → use `anyhow` context in startup code or a `thiserror` enum (§8, dependency needs OK)
- crates/fenestra/src/logging.rs: log-dir choice is mixed into `init_log` → pull it into a small pure function that takes the two env values, so it can be unit tested
- crates/fenestra-platform/src/instance_lock.rs: `Display`/`Error` written by hand → derive with `thiserror` as §8 prescribes (dependency needs OK)
- crates/fenestra-platform/src/instance_lock.rs: single-instance mutex name is a bare "Fenestra" (no namespace prefix, collision-prone) → name it `Local\Fenestra-<fixed GUID>`; never `Global\`, which would stop other users and Remote Desktop sessions from running their own Fenestra
- crates/fenestra-platform/src/instance_lock.rs: hand-rolled `CloseHandle` in `InstanceLock::drop` → use the `windows` crate's `Owned<HANDLE>`, which already closes on drop
- crates/fenestra/src/main.rs: `init_log` runs before the instance lock, so a second launch prunes and appends to the running instance's log files → acceptable for now; revisit when log pruning or file naming changes
