# Spike D — Engine-Independent Sandbox Lifecycle Findings

**Status:** Completed (isolated spike on branch `spike/sandbox-lifecycle`, branched directly from `main` `6a0ce6a`; **do not merge into `main`**)

**Verdict:** **CONDITIONAL GO**

A zero-dependency Docker CLI backend behind a thin Pond-owned `SandboxBackend` contract cleanly validates availability probing, hardened container creation, command execution with `stdout`/`stderr`/exit codes, timeout enforcement, workspace persistence after container removal, unexpected kill recovery, and RAII cleanup on Linux (`Docker 29.10.2`). Docker should remain Pond's **leading optional sandbox candidate** — **not** a mandatory dependency and **not** a complete VM-grade security boundary.

### Evidence Labels

- **`DOC`** — Official documentation evidence.
- **`BUILD`** — Compilation / static check evidence.
- **`AUTO`** — Automated runtime test or scripted CLI execution.
- **`MANUAL`** — Direct human interactive observation.
- **`BLOCKED`** — Environment limitation prevents verification.
- **`UNTESTED`** — No direct evidence collected yet.

## 1. Environment & Docker Version

| Item | Observed Value | Evidence |
| --- | --- | --- |
| OS / Host | Linux `x86_64` (CachyOS rolling, kernel `7.4.0-6-cachyos`) | `AUTO` |
| Rust / Cargo | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` / `cargo 1.99.1` | `AUTO` |
| Docker CLI & Server | `Docker version 29.10.2, build 57d3ebd50e` (`OSType=linux`) | `AUTO` |
| Cgroup driver / version | `systemd`, `CgroupVersion=2` | `AUTO` |
| Security options | `[name=seccomp,profile=builtin name=cgroupns]` (**rootful daemon** — `rootless=false`) | `AUTO` |
| Host user | `uid=1000`, `gid=1000`, member of `docker` group | `AUTO` |
| Cached base image used | `python:3.12-slim` (already cached locally; zero `docker pull`) | `AUTO` |
| Third-party Rust deps | **None** (`0` external crates in `Cargo.toml`) | `BUILD` |

## 2. Sandbox Boundary Diagram & Integration Tradeoffs

```mermaid
flowchart TD
    Core["Pond Core / Future Orchestrator<br/>(SandboxSpec, ExecRequest, ExecResult, SandboxError)"]
    Trait["SandboxBackend Trait + ManagedSandbox RAII<br/>(src/core.rs — zero Docker imports)"]
    DockerCLI["DockerCliBackend<br/>(src/docker.rs — std::process::Command)"]
    Future["Future Backends<br/>(Podman CLI / Rootless / OS Sandbox / MicroVM)"]
    Daemon["Host Docker Daemon (rootful on dev host)<br/>(Containers labeled pond.managed=true)"]
    WS["Disposable Host Workspace Dir<br/>(/tmp/pond-spike-d-* → /workspace:rw)"]

    Core <--> Trait
    Trait --- DockerCLI
    Trait -.-> Future
    DockerCLI <-->|"docker CLI subprocess"| Daemon
    Daemon --- WS
```

### Integration Approach Comparison

| Approach | External Deps | Pros | Cons | Decision |
| --- | --- | --- | --- | --- |
| **Docker CLI subprocess (`std::process::Command`)** | **0** | Instant compile (`0.49 s`), works across Linux sockets, Rootless sockets, Windows named pipes, and Docker contexts; trivial to adapt to Podman CLI. | Process-spawn overhead per command; must parse CLI exit codes/stderr. | **Selected** for Spike D |
| Docker Engine HTTP/Unix API | High (HTTP/async) | Direct structured JSON/stream framing. | Requires custom socket/named-pipe + HTTP framing; duplicates CLI behavior. | Deferred |
| Rust Docker crate (e.g., `bollard`) | Very high (async/TLS/serde) | Typed Engine API bindings. | Large transitive graph, API churn, unnecessary for low-frequency sandbox ops. | Rejected for spike |
| Future alternative backend (Podman / microVM) | Backend-specific | Stronger rootless defaults or true VM kernel isolation. | Different installation footprint; unvalidated in Pond. | Preserved behind `SandboxBackend` |

## 3. Demonstrated Lifecycle & Test Evidence Matrix

| Capability / Test | Evidence | Result | Observed Output |
| --- | --- | --- | --- |
| `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy -- -D warnings` | `BUILD` | **PASS** | Zero warnings; clean debug build **`0.49 s`**. |
| `WorkspaceConfig` rejects relative path, `/`, and `docker.sock` | `AUTO` | **PASS** | Returned `SandboxError::InvalidConfig`. |
| `build_create_args` includes hardening flags & omits `--privileged` | `AUTO` | **PASS** | `--cap-drop ALL`, `no-new-privileges:true`, `--read-only`, `--network none`, `--cpus`, `--memory`, `--memory-swap`, `--pids-limit`, `--user`, `pond.managed=true`. |
| Missing Docker binary (`--binary /nonexistent/docker`) | `AUTO` | **PASS** | `RuntimeUnavailable`, exit `1`. |
| Unreachable daemon (`unix:///nonexistent/pond.sock`) | `AUTO` | **PASS** | `DaemonUnreachable`, exit `1`. |
| Live probe (`docker --version` + `docker info`) | `AUTO` | **PASS** | `available=true`, `rootless=false`, `cgroup_version=2`. |
| Live create → exec → `stdout`/`stderr`/exit `0` → stop → remove | `AUTO` | **PASS** | Captured `pond-stdout` / `pond-stderr`, exit `0`, `orphans=0`. |
| Workspace persistence after container removal | `AUTO` | **PASS** | `/tmp/pond-spike-d-*/out.txt` (`saved-data`) readable on host after `rm -f`, owned by `uid=1000`, `gid=1000`. |
| Nonzero command exit (`exit 7`) + `stderr` capture | `AUTO` | **PASS** | `exec.exit_code=7`, `stderr="boom"`. |
| Live security hardening (non-root, RO rootfs, network disabled) | `AUTO` | **PASS** | `id -u` = `1000`; `touch /ro-blocked` failed with read-only error; TCP connect to `1.1.1.1:80` failed. |
| Live command timeout (`sleep 30`, `500 ms` limit) | `AUTO` | **PASS** | Killed `docker exec`, stopped container, returned `TimedOut`, cleaned up. |
| Unexpected container kill (`docker kill` before `exec`) | `AUTO` | **PASS** | Returned `ExecutionFailed` (after fixing Docker 29.x exit-code `1` handling) and removed dead container. |
| RAII cleanup after test panic | `AUTO` | **PASS** | When the initial test run panicked before `destroy()`, `ManagedSandbox::drop` still removed the container (`orphans=0`). |
| Linux Rootless Docker mode | `DOC` / `UNTESTED` | **UNTESTED** | Dev host runs rootful Docker daemon (`rootless=false`). |
| Windows Docker Desktop / WSL 2 behavior | `DOC` / `UNTESTED` | **UNTESTED** | No Windows host available. |

## 4. Security Evaluation

### Verified Guarantees (`AUTO` on Docker `29.10.2`)
- **Non-root execution:** Container ran as `uid=1000:1000`; files written to `/workspace` matched host `uid=1000`, `gid=1000`.
- **Read-only root filesystem:** `--read-only` blocked writes outside `/workspace` and the bounded `--tmpfs /tmp:rw,noexec,nosuid,size=64m`.
- **Explicit scoped mounts only:** Only disposable `/tmp/pond-spike-d-*` directories mounted; validator rejects relative paths, `/`, and `docker.sock`/`podman.sock`; `$HOME` and repo root were never mounted.
- **No privileged mode & dropped capabilities:** `--cap-drop ALL` and `--security-opt no-new-privileges:true` applied; `--privileged` never emitted.
- **Network-disabled execution:** `--network none` blocked outbound TCP from Python inside the container.
- **Resource-limit flags accepted:** `--cpus 1.0`, `--memory 256m`, `--memory-swap 256m`, `--pids-limit 64` accepted on cgroups v2 *(stress/OOM enforcement itself was not benchmarked)*.
- **Deterministic failure cleanup:** `ManagedSandbox` RAII drop removed containers even during test panics; `pond.managed=true` label sweep returned `0` orphans.

### Security Limitations & Qualifications (Not a Complete Boundary)
- **Shared host kernel (`DOC`):** Containers share the Linux kernel — Docker is strong **development/process isolation**, not VM-grade isolation against kernel exploits.
- **Rootful host daemon trust:** This host runs **rootful Docker** and the user belongs to the `docker` group, which is effectively root-equivalent on the host if untrusted code could reach the daemon socket (which Pond must never mount or expose).
- **Orphan risk on hard `SIGKILL` of Pond:** RAII `Drop` does not run on `SIGKILL` or power loss; production needs a startup sweep of stale `pond.managed=true` containers (and optional container self-expiry).
- **Offline base images:** Provisioning requires a pre-pulled local image (`python:3.12-slim` here).
- **Evaluator availability & Windows caveats:** Docker may be missing on evaluator machines; Windows has no Rootless mode, suffers I/O/`inotify` overhead on `/mnt/c` bind mounts under WSL 2, and Docker Desktop licensing applies to large commercial organizations (`DOC`).

## 5. Implementation Findings & Maintenance Analysis

- **Real Docker CLI `29.10.2` quirk caught by live test:** We initially assumed `docker exec` returns exit code `125` for a stopped container. Live `docker 29.10.2` returned **exit code `1`** with `Error response from daemon: container <id> is not running`. Matching `exit_code != 0` with the daemon error prefix resolved it cleanly.
- **Zero-dependency footprint:** `Cargo.toml` has **zero external crates**, clean debug build took **`0.49 s`**, debug binary is **`5.8 MiB`** (`5,989,056` B), and `cargo test` (including 5 live container tests) finished in **`3.07 s`**.
- **Line counts:** `core.rs` (`213`), `docker.rs` (`326`), `main.rs` (`206`), `lib.rs` (`2`), `tests/sandbox_tests.rs` (`318`).

## 6. Decision Matrix

| Criterion | Assessment | Primary Evidence |
| --- | --- | --- |
| Docker integration feasibility | **Strong** — CLI subprocess works cleanly on `Docker 29.10.2` with zero third-party deps. | `AUTO`, `BUILD` |
| Backend replaceability | **Strong** — `src/core.rs` contains zero Docker concepts; `SandboxBackend` cleanly isolates CLI logic. | `BUILD` |
| Workspace persistence | **Strong** — files survived container stop/removal with matching `1000:1000` ownership on Linux. | `AUTO` |
| Execution lifecycle | **Strong** — create, multi-exec, `stdout`/`stderr`, nonzero exit (`7`), timeout, and external kill all behaved deterministically. | `AUTO` |
| Cleanup reliability | **Good** — RAII drop cleaned up even on test panic; hard `SIGKILL` still needs startup orphan sweep. | `AUTO`, `DOC` |
| Isolation characteristics | **Good (dev isolation)** — non-root, RO rootfs, `--network none`, `--cap-drop ALL`, `no-new-privileges`, cgroups v2 flags verified. | `AUTO` |
| Security limitations | **Material caveats** — shared kernel, rootful daemon host trust, no VM boundary; not safe to claim "bulletproof sandbox". | `DOC`, `AUTO` |
| Dependency complexity | **Minimal** — `0` external crates, `0.49 s` clean build, `5.8 MiB` debug binary. | `BUILD` |
| Developer ergonomics | **Strong** — straightforward `std::process::Command` wrapper; easy to inspect and debug. | `BUILD`, `AUTO` |
| Cross-platform implications | **Mixed** — Linux rootful verified; Linux Rootless and Windows Docker Desktop/WSL 2 remain `UNTESTED`. | `DOC`, `UNTESTED` |

## 7. Verdict & Next Recommended Action

**Verdict: CONDITIONAL GO**

Docker (via a thin CLI subprocess backend behind `SandboxBackend`) **should remain Pond's leading optional sandbox candidate** because it delivers reliable disposable lifecycle management, workspace persistence, practical hardening, and zero extra Rust dependencies.

Conditions before locking `ADR-04`:
1. Keep Docker strictly **optional** with explicit unavailable fallback (never block Pond startup or demos).
2. Add startup sweeping for stale `pond.managed=true` containers in any production implementation.
3. Explicitly communicate container isolation vs. VM-grade security boundaries (especially on rootful daemons).
4. Validate Linux **Rootless** mode and **Windows Docker Desktop (WSL 2)** mount/UID behavior when those environments are available.

**Recommended next step:** Return to architectural decision consolidation across Spikes A, A.1, C, and D (or run optional Spike B for Lua if desired) before beginning any production Minimal Prototype implementation. Do not merge `spike/sandbox-lifecycle` into `main`.
