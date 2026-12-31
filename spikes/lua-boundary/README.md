# Pond — Spike B: Lua Boundary & Extensibility Evaluation

Isolated, disposable Rust prototype evaluating **embedded Lua 5.4** (`mlua 0.12.3`, statically vendored) for declarative UI configuration, dynamic reload, and a narrow extension command boundary. This crate is **not** production Pond code and includes no GPUI, Goose, ACP, or Docker dependencies.

## Layout

| File | Responsibility |
| --- | --- |
| `src/state.rs` (`175` lines) | Rust-owned `AppState`, `UiConfig`, `ExtensionAction`, and explicit validation rules. Zero `mlua` imports. |
| `src/lua_host.rs` (`239` lines) | Restricted Lua 5.4 VM builder (`StdLib` whitelist + explicit removal of `dofile`/`loadfile`/`load`, `ChunkMode::Text`, 4 MiB memory cap, 200k instruction budget), config reload, and narrow `pond.*` read-only extension API. |
| `src/main.rs` (`159` lines) | Minimal CLI (`benchmark`, `eval <path>`) measuring cold/warm load, 100x reloads, extension call latency, and RSS. |
| `tests/lua_boundary_tests.rs` (`259` lines) | 10 automated tests covering valid load, syntax errors, schema/type errors, Rust validation, runtime errors, missing script, state-preserving reload, 100x reloads, error recovery, sandbox limits, and extension commands. |

## Reproduction Commands

Run from `spikes/lua-boundary/`:

```bash
# Static checks
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings

# Run all 10 tests
cargo test -- --nocapture

# Build release binary and run benchmark
cargo build --release
./target/release/pond-lua-boundary-spike benchmark

# Evaluate a single Lua config file
./target/release/pond-lua-boundary-spike eval path/to/config.lua
```

See [FINDINGS.md](FINDINGS.md) for measured data, approach comparisons, GPUI integration constraints, security findings, decision matrix, and recommendation.
