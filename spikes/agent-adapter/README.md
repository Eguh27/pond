# Pond — Spike C: Agent Adapter Feasibility

Isolated, disposable CLI and library prototype validating an engine-independent agent adapter over **Agent Client Protocol (ACP) v1** with **Goose**. This crate is **not** production Pond code and introduces no GPUI, database, Docker, Telegram, scheduler, or memory dependencies.

## Layout

| File | Responsibility |
| --- | --- |
| `src/core.rs` | Pond-facing engine-independent contracts (`EngineInfo`, `EngineEvent`, `EngineError`, `PermissionDecision`, `SubprocessSpec`). Zero ACP or Goose imports. |
| `src/acp.rs` | Generic ACP v1 subprocess client adapter built on `agent-client-protocol 5.10.0`. |
| `src/goose.rs` | Goose-specific binary lookup (`~/.local/bin/goose` / `PATH` / override), `acp` args, and `GOOSE_DISABLE_KEYRING=1`. Zero hardcoded secrets. |
| `src/fake_agent.rs` | **Synthetic ACP v1 test server** strictly for deterministic `stdio` subprocess tests (never presented as live Goose). |
| `src/main.rs` | Minimal zero-dep CLI (`goose`, `acp`, and `fake-acp-server` modes). |
| `tests/adapter_tests.rs` | Automated tests covering config, missing binary, streaming, permission deny/allow, cancellation, and abrupt crash handling. |

## Reproduction Commands

Run from `spikes/agent-adapter/`:

```bash
# Static checks & automated test suite (uses synthetic ACP v1 subprocess)
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test

# Build CLI binary
cargo build

# Live Goose ACP initialization probe (requires goose installed locally)
./target/debug/pond-agent-adapter-spike goose --cwd /tmp --probe-only

# Live Goose session/new probe (reports GOOSE_PROVIDER error if no provider is configured)
./target/debug/pond-agent-adapter-spike goose --cwd /tmp

# Missing binary failure check
./target/debug/pond-agent-adapter-spike goose --binary /nonexistent/goose --probe-only

# Synthetic ACP v1 streaming demo (not live Goose)
./target/debug/pond-agent-adapter-spike acp \
  --cmd ./target/debug/pond-agent-adapter-spike \
  --arg fake-acp-server \
  --prompt "hello"
```

See [FINDINGS.md](FINDINGS.md) for verified results, adapter boundary diagram, decision matrix, limitations, and verdict.
