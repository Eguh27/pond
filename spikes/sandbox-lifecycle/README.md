# Pond — Spike D: Engine-Independent Sandbox Lifecycle

Isolated, disposable Rust prototype validating a thin, backend-independent sandbox lifecycle abstraction backed by the **Docker CLI** (`std::process::Command`). This crate has **zero third-party dependencies** and is **not** production Pond code.

## Layout

| File | Responsibility |
| --- | --- |
| `src/core.rs` | Pond-owned sandbox contracts (`SandboxId`, `WorkspaceConfig`, `ResourceLimits`, `NetworkPolicy`, `SandboxSpec`, `ExecRequest`, `ExecResult`, `RuntimeStatus`, `SandboxError`, `SandboxBackend`, `ManagedSandbox`). Zero Docker, Goose, ACP, or GPUI imports. |
| `src/docker.rs` | `DockerCliBackend` implementation using pure Rust `std::process::Command` with hardening flags, timeout polling, and label-based orphan tracking (`pond.managed=true`). |
| `src/main.rs` | Minimal CLI (`probe`, `smoke`, `list-orphans`). |
| `tests/sandbox_tests.rs` | Unit tests (no Docker required) and live Docker integration tests (lifecycle, persistence, UID ownership, nonzero exit, non-root/RO-rootfs/network-disabled checks, timeout, unexpected kill). |

## Reproduction Commands

Run from `spikes/sandbox-lifecycle/`:

```bash
# Static checks
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings

# Run unit tests + live Docker integration tests (uses local cached image)
POND_SPIKE_IMAGE=python:3.12-slim cargo test -- --nocapture

# Probe Docker availability & failure modes
cargo build
./target/debug/pond-sandbox-lifecycle-spike probe
./target/debug/pond-sandbox-lifecycle-spike probe --binary /nonexistent/docker
./target/debug/pond-sandbox-lifecycle-spike probe --docker-host unix:///nonexistent/pond.sock

# Run full disposable lifecycle smoke test (creates & cleans /tmp/pond-spike-d-*)
./target/debug/pond-sandbox-lifecycle-spike smoke --image python:3.12-slim --user 1000:1000

# Check for lingering Pond-managed containers
./target/debug/pond-sandbox-lifecycle-spike list-orphans
```

See [FINDINGS.md](FINDINGS.md) for measured results, security evaluation, tradeoff analysis, decision matrix, and verdict.
