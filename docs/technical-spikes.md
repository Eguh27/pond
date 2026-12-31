# Pond — Technical Spikes

**Status:** Phase 02 — Specification Only (**Not Implemented**)

Smallest isolated experiments required to validate Pond's candidate technologies before creating production code.

## Governance and Isolation Rules

Per [engineering-rules.md](engineering-rules.md):
- Run each spike on its own isolated branch/worktree (e.g., `spike/a-native-window`) or clearly marked disposable spike directory.
- Spikes are an explicit TDD exception and must **never** be silently merged or promoted into production code.
- Promote validated learnings via documentation/ADRs; re-implement production code cleanly with tests once approved.
- Do not install global packages or add permanent dependencies to `main` during spikes.

## Recommended Execution Order

```mermaid
flowchart LR
    A["Spike A: Native Window (GPUI)"]
    C["Spike C: Agent Adapter (Goose ACP)"]
    D["Spike D: Sandbox Lifecycle (Docker)"]
    B["Spike B: Lua Boundary (Optional)"]

    A --> C
    C --> D
    A -.->|"Only if extensibility needed"| B
```

Spike A validates the core native-desktop bet first; Spikes C and D validate execution boundaries; Spike B is optional because the minimal prototype does not require Lua.

---

### Spike A — Native Window (`GPUI`)

- **Hypothesis:** A minimal `gpui` + `gpui_platform` binary compiles and opens a responsive, keyboard-navigable native window on Linux (Wayland/X11 + Vulkan) and Windows (MSVC + DirectX 11) with acceptable developer ergonomics. **Independently executable before Goose, Docker, or Lua integration.**
- **Minimal scope:** One window, two-panel layout (navigation sidebar + content view), local navigation state (`Entity<T>`), one keyboard-focusable action button with AccessKit role/label, and a background timer/channel updating visible status text without blocking input.
- **Dependencies:** Rust stable, `gpui`, `gpui_platform` (`wayland`, `x11` on Linux); OS graphics/windowing prerequisites listed in [technical-validation.md](technical-validation.md).
- **Success criteria:**
  - Compiles and launches natively on Linux and Windows without browser components.
  - Resizing, clicking, and `Tab` / `Enter` keyboard navigation work smoothly while background updates arrive.
  - At least one OS screen-reader or accessibility inspector confirms the labeled button role/name.
- **Failure criteria:**
  - Unresolvable build/linker failure or Vulkan/DirectX startup crash on primary dev hardware.
  - UI freezes during background channel updates or unusable keyboard focus handling.
  - Breaking API friction prevents building the two-panel layout within a short bounded spike.
- **Evidence to collect:** Exact crate versions, required system packages/patches, clean and incremental build times, release binary size, idle/active RAM snapshot, Wayland/X11/Windows launch screenshots or logs, accessibility check notes.
- **Cross-platform considerations:** Primary targets are Linux (Wayland/X11 feature flags, Vulkan ICD availability) and Windows (MSVC toolchain, VS Build Tools 2022, CMake, DirectX 11/DirectWrite); macOS remains deferred.
- **Stop condition:** Stop once all success criteria and evidence are recorded, or immediately if a failure criterion triggers or platform workaround churn exceeds a bounded spike effort; do not expand into production views.
- **Cleanup requirements:** Delete or archive the spike branch/worktree after recording results; leave `main` untouched.

---

### Spike B — Lua Boundary (`mlua`) *(Optional)*

- **Hypothesis:** `mlua` can execute a small, sandboxed configuration/hook script that safely updates simple state without exposing host filesystem/process access or destabilizing the host app.
- **Minimal scope:** Load one text-only Lua/Luau script (`ChunkMode::Text`), restrict `_ENV` (or enable Luau `sandbox(true)`), apply a memory limit and instruction/interrupt watchdog, expose one read-only state getter and one constrained setter, and test syntax error, runtime error, infinite loop, and memory-exhaustion inputs.
- **Dependencies:** Rust stable, `mlua` (evaluate Lua 5.4 `vendored` vs. Luau).
- **Success criteria:**
  - Valid script updates target state predictably.
  - Invalid syntax, runtime errors, infinite loops, and over-memory allocations fail cleanly with descriptive errors and without crashing or hanging the host process.
  - No `os`, `io`, or arbitrary Rust host functions are reachable from the script.
- **Failure criteria:**
  - Excessive C-build/toolchain friction across Linux and Windows.
  - Inability to reliably interrupt runaway scripts or enforce memory caps.
  - Ergonomic/maintenance cost clearly outweighs benefits over declarative TOML/JSON config.
- **Evidence to collect:** Feature flags used, compile/binary overhead delta, error output for all 4 failure cases, and a clear go/defer recommendation for ADR-02.
- **Cross-platform considerations:** Verify C-compiler / `vendored` Lua or Luau build behavior on Linux and Windows (MSVC); macOS remains deferred.
- **Stop condition:** Stop once all 4 failure cases and valid-script update are recorded, or immediately if toolchain/sandboxing failures trigger; do not wire Lua into production UI.
- **Cleanup requirements:** Discard spike branch/worktree after capturing results; do not leave `mlua` in `main` unless Option 2 is formally approved.

---

### Spike C — Agent Adapter (`goose acp`)

- **Hypothesis:** Pond can drive `goose acp` as a managed subprocess over `stdio` behind Pond's `AgentEngine` contract, streaming updates, handling permission requests, cancelling turns, and cleanly exiting without leaking Goose types above the adapter.
- **Minimal scope:** CLI/library probe (no full UI required) implementing `AgentEngine` with `MockEngineAdapter` and `GooseAcpAdapter`: run `initialize`, `session/new`, `session/prompt`, capture `session/update` chunks and `requestPermission`, respond with deny, trigger `session/cancel`, and test missing-binary and invalid-provider failure paths.
- **Dependencies:** Rust stable, local `goose` binary installed on test machine (explicitly approved before installing), valid provider env var or mock endpoint if testing live turns.
- **Success criteria:**
  - Subprocess starts, negotiates `initialize`, streams structured Pond events, respects `requestPermission` denial, and cancels without hanging.
  - Terminating the host exits the `goose acp` child cleanly (no orphan process).
  - Swapping to `MockEngineAdapter` requires zero changes to caller logic.
- **Failure criteria:**
  - Undocumented protocol mismatches, unrecoverable `stdio` deadlocks, or orphaned child processes on cancel/exit.
  - Keyring failures block headless execution even with env-var configuration.
- **Evidence to collect:** Exact `goose --version`, captured sanitized JSON-RPC transcript (`initialize`, `session/new`, `session/update`, `requestPermission`, `cancel`), orphan-process check (`ps`/Task Manager), Windows `stdio` notes if tested.
- **Cross-platform considerations:** Verify `stdio` pipe buffering, EOF/termination semantics, and keyring vs. env-var secret behavior on Linux first and Windows second; macOS remains deferred.
- **Stop condition:** Stop once streaming, permission denial, cancellation, and clean exit are verified (or a failure criterion triggers); do not build UI chat views inside this spike.
- **Cleanup requirements:** Terminate test processes, remove temporary test session/config files, never commit API keys or personal logs, and dispose of spike branch/worktree.

---

### Spike D — Sandbox Lifecycle (`Docker`)

- **Hypothesis:** A thin `SandboxAdapter` can detect Docker availability, create a constrained temporary workspace container, run a harmless command, clean up deterministically, and degrade cleanly when Docker is absent or stopped.
- **Minimal scope:** Detect Docker daemon status; when available, launch a minimal pre-pulled container with `--network none`, `--cpus`, `--memory`, `--pids-limit`, non-root `--user`, and a disposable temp bind mount; verify write/read inside mount, stop/remove container, and test the exact same flow with Docker unreachable.
- **Dependencies:** Rust stable, Docker Engine (already `29.10.2` on Linux host; test Rootless if configured) and a small local test image.
- **Success criteria:**
  - Clean detection returns structured status (`available` vs. `unavailable` with reason) without panicking.
  - Network access inside container is blocked; resource limits apply; file permissions on mounted temp dir are documented accurately.
  - Container is removed deterministically after completion, failure, or simulated interruption (labeled for sweep).
- **Failure criteria:**
  - Unrecoverable container/file-ownership locks on Linux host or WSL 2 bind mounts.
  - Unclear error handling or crashes when Docker daemon is stopped or missing.
- **Evidence to collect:** Docker version, Rootless vs. rootful notes, exact flags tested, UID/GID ownership result on created files, orphan-container check (`docker ps -a`), unavailable-state output.
- **Cross-platform considerations:** Linux covers native Docker Engine and Rootless UID/GID bind-mount behavior; Windows covers Docker Desktop over WSL 2 (no Rootless mode, avoid `/mnt/c` bind mounts); macOS remains deferred.
- **Stop condition:** Stop once both available and unavailable lifecycle flows are recorded (or a failure criterion triggers); do not add image management or container UI.
- **Cleanup requirements:** Remove test containers and temp directories created by the spike; keep no lingering images/volumes beyond what existed prior; remove spike branch/worktree.
