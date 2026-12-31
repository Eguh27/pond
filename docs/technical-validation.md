# Pond — Technical Validation

**Status:** Phase 02 — Technical Validation & Minimal Prototype Specification

Evaluation of Pond's candidate technologies against primary documentation and local environment checks. No candidate becomes a permanent commitment until its corresponding spike in [technical-spikes.md](technical-spikes.md) passes.

## 1. Validation Summary

| Candidate | Status | Key Verified Fact | Main Risk |
| --- | --- | --- | --- |
| Rust | **Proposed — Baseline** | `rustc 1.99.1` and `cargo 1.99.1` verified locally on Linux; native cross-platform compilation. | Compile times, binary size, Windows MSVC build tooling. |
| GPUI (`zed-industries/gpui`) | **Proposed — Pending Spike A** | Standalone Apache-2.0 repo on crates.io with Windows DirectX/DirectWrite, Linux Vulkan (Wayland/X11), and AccessKit adapters. | Pre-1.0 API breaking changes, no MSRV guarantee, Linux Vulkan driver dependency. |
| Lua (`mlua-rs/mlua`) | **Proposed — Optional, Pending Spike B** | Mature bindings for Lua 5.1–5.5, LuaJIT, and Luau with sandboxing hooks, memory limits, and `serde`/`UserData` interop. | Added runtime complexity and unsafe host-callback exposure; unnecessary for MVP UI. |
| Goose (`aaif-goose/goose`) | **Proposed — Pending Spike C** | Documented `goose acp` subprocess speaks JSON-RPC 2.0 over `stdio` with streaming updates, cancellation, and permission requests. | `goose` is not installed locally; upstream protocol evolution; permission callbacks are not a sandbox. |
| Docker | **Proposed — Optional, Pending Spike D** | Local Linux host has `Docker 29.10.2`; supports resource limits, `--network none`, and Linux-only Rootless mode. | Not safe to assume installed on Windows or lecturer machines; shared kernel is not a complete security boundary. |
| MCP | **Deferred (Custom Client)** | Open JSON-RPC 2.0 standard (`stdio` and Streamable HTTP); Goose already embeds an MCP client and accepts `mcpServers` via ACP. | Duplicating client logic inside Pond early; tool execution requires explicit consent UI. |

## 2. Rust

**Verified facts:**
- Local Linux host runs `rustc 1.99.1` and `cargo 1.99.1` (no `goose` binary installed).
- Required foundation for GPUI and native cross-platform binaries without a browser runtime.

**Trade-offs & unknowns:**
- Windows GPUI builds require the **MSVC** Rust toolchain (`x86_64-pc-windows-msvc`), Visual Studio Build Tools 2022 (Desktop development with C++), and CMake.
- Dependency graph size and clean build duration are unmeasured and must be captured during Spike A.

## 3. GPUI (`zed-industries/gpui`)

**Verified facts (official repo & crates.io docs):**
- **Maturity & licensing:** Spun out of the Zed monorepo into a standalone Apache-2.0 repository (`zed-industries/gpui`) published on crates.io (`gpui` + `gpui_platform`). Explicitly **pre-1.0** with breaking API changes between releases and **no MSRV guarantee** (tracks latest stable Rust).
- **Architecture & state:** Hybrid immediate/retained GPU-accelerated UI built around `Entity<T>`, `Render`, `Context<T>`, `cx.listener()`, and `cx.notify()`. Views persist state on entities and redraw reactively.
- **Platform backends:**
  - **Windows:** DirectX 11 / Direct3D rendering with DirectWrite text shaping.
  - **Linux:** Vulkan / Blade rendering with explicit Cargo features `gpui_platform/wayland` and `gpui_platform/x11` (not enabled by default; selects Wayland if `WAYLAND_DISPLAY` is set, else X11 if `DISPLAY` is set). Requires system headers/libs (`fontconfig`, `libwayland-dev`, `libxkbcommon-dev`, `libxcb1-dev`, `libxkbcommon-x11-dev`, Vulkan ICD loader and drivers). Fails with `NoSupportedDeviceFound` if Vulkan cannot initialize.
  - **Upstream README patches:** Documents optional `[patch.crates-io]` git overrides (e.g., `calloop` Linux idle-callback limit and `khronos-egl` error handling), confirming active edge-case fixes.
- **Accessibility:** Ships **AccessKit** adapters (`crates/gpui/src/window/a11y.rs`) wired to macOS native accessibility, Windows UI Automation, and Linux AT-SPI over D-Bus (Wayland and X11). Supports `.role()`, `.aria_label()`, `.focusable()`, `.tab_stop(true)`, and keyboard-only `focus_visible`. Docs advise testing with platform screen readers (VoiceOver, Narrator, Orca) because supported roles/states vary by platform.
- **Ecosystem:** Community kits (e.g., `gpui-component`) exist, though Pond should avoid extra UI crate commitments until Spike A validates raw GPUI ergonomics.

**Verdict:** Appropriate candidate for Pond's standalone native desktop requirement, conditional on **Spike A** validating Linux and Windows builds, layout, keyboard navigation, and rendering responsiveness.

## 4. Lua Integration (`mlua-rs/mlua`)

**Verified facts (official `mlua` docs):**
- Supports Lua 5.1–5.5, LuaJIT, and Luau (auto-vendored). The `vendored` feature compiles Lua/LuaJIT statically from source.
- Supports `UserData`, `serde` conversion (`LuaSerdeExt`), `async`, `send`, and typed errors (`mlua::Error`).
- **Sandboxing controls:**
  - `Chunk::set_mode(ChunkMode::Text)` rejects untrusted binary bytecode chunks.
  - `Chunk::set_environment` replaces `_ENV` to restrict accessible globals and standard libraries.
  - `set_memory_limit` caps heap allocations (produces `Error::MemoryError` when using custom allocator).
  - Non-Luau: `set_hook(HookTriggers::every_nth_instruction)` guards against infinite loops.
  - Luau: `sandbox(true)` makes libraries/globals read-only, and `set_interrupt_oneshot` / `InterruptHandle::arm` cancels runaway loops from another thread.
- **Limitation:** Lua sandboxing does **not** protect the host if Rust exposes permissive filesystem, process, or network callbacks into the script environment.

### Approach Comparison

| Option | Pros | Cons | Recommendation |
| --- | --- | --- | --- |
| **1. GPUI with Rust only** (declarative TOML/JSON config) | Simplest build and debugging; compile-time safety; smallest runtime surface; full native AccessKit control. | Less runtime extensibility without recompilation. | **Use for Minimal Prototype** (zero scripting dependency needed to validate core architecture). |
| **2. GPUI with Lua config & behavior hooks** (Rust owns UI and security) | Keeps UI type-safe and accessible while enabling user-editable config, themes, keymaps, or narrow hooks later. | Extra runtime, embedding glue, script error UX, and sandbox hardening. | **Optional / Deferred pending Spike B** (adopt only if concrete extensibility value is shown). |
| **3. GPUI with Lua-driven UI declaration layer** | Dynamic UI layouts without recompiling Rust. | High marshaling cost, brittle debugging, weaker static typing, harder AccessKit/state fidelity, duplicated UI abstractions. | **Rejected for initial prototype / MVP** (not prohibited forever; revisitable if post-MVP needs justify it). |

## 5. Goose Integration (`aaif-goose/goose`)

**Verified facts (official Goose docs & source):**
- **Primary documented integration — `goose acp`:** Runs Goose as an Agent Client Protocol (ACP) subprocess speaking JSON-RPC 2.0 over `stdin`/`stdout` (`stderr` carries logs).
  - Client → Server methods: `initialize`, `session/new` (accepts `cwd` and `mcpServers`), `session/load`, `session/prompt`, `session/cancel`.
  - Server → Client notifications: `session/update` (`agent_message_chunk`, `agent_thought_chunk`, `tool_call`, `tool_call_update`).
  - Server → Client request: `requestPermission` (bidirectional approval flow).
  - Official docs explicitly warn: *"Permission callbacks are not a sandbox: goose's configured mode determines when approval is requested."*
- **Secondary documented integration — `goose run`:** Supports `--output-format json` and `--output-format stream-json` for one-shot/batch automation. Lacks interactive permission callbacks and multi-turn session control.
- **Configuration & secrets:** `config.yaml` stores provider/model settings (`active_provider`, `providers`) and **ignores API keys placed inside it**. Keys come from the OS keyring (`goose configure`), provider environment variables (highest precedence), or plaintext `secrets.yaml` fallback (headless Linux without D-Bus secrets service, containers, or `GOOSE_DISABLE_KEYRING=1`).

**Recommendation:**
- Integrate Goose **exclusively as an external `goose acp` subprocess** behind Pond's engine-independent adapter contract (`AgentEngine`). Do **not** link internal Goose Rust crates directly and do **not** expose Goose-specific schemas to the UI.
- Provide a built-in `MockEngineAdapter` implementing the same contract so Pond runs offline, tests deterministically, and demonstrates cleanly without Goose or LLM API keys installed.
- Treat `goose` as an **external, user-installed optional dependency** for initial development and demos.

## 6. Docker Sandbox

**Verified facts (official Docker docs):**
- **Isolation vs. security boundary:** Containers share the host OS kernel. Runtime flags (`--cpus`, `--memory`, `--pids-limit`, `--network none`, `--user`, and scoped bind mounts) constrain resources, network, and paths, **not** kernel-level exploits or overly broad host mounts.
- **Linux:** Supports native Docker Engine and **Rootless mode** (`RootlessKit`, `newuidmap`/`newgidmap` via `uidmap`, at least 65,536 subordinate UIDs/GIDs in `/etc/subuid` and `/etc/subgid`, user-mode networking like `slirp4netns` or `gvisor-tap-vsock`). Bind-mount UID/GID ownership mismatches require explicit handling.
- **Windows:** **No native Rootless mode.** Docker Desktop runs a Linux VM over WSL 2 (resource limits configured via `%USERPROFILE%\.wslconfig`). Official docs warn against bind-mounting Windows host paths (`/mnt/c/...`) due to severe I/O and `inotify` degradation.
- **Licensing:** Docker Desktop is free for personal use, education, open-source projects, and small businesses (fewer than 250 employees and under USD 10M annual revenue); larger commercial organizations require a paid subscription. Standalone Linux Docker Engine does not require a Docker Desktop subscription.
- **Offline behavior:** Creating containers offline requires pre-pulled base images.

### Scenario Suitability

| Scenario | Suitability | Rationale |
| --- | --- | --- |
| Initial development | Suitable (optional) | Docker `29.10.2` is already present on the Linux dev machine. |
| Local user execution | Suitable when installed | Provides practical resource/network/workspace limits with graceful unavailable fallback. |
| Lecturer demonstration | **Unsafe to assume installed** | Pond must launch and run cleanly with an explicit "Sandbox unavailable" state when Docker is absent or stopped. |
| Portable deployment | **Unsuitable to bundle** | Cannot ship a kernel VM/daemon inside a lightweight desktop binary; keep Docker an external optional prerequisite. |

## 7. MCP (Model Context Protocol)

**Verified facts (`modelcontextprotocol.io` specification `2026-07-28`):**
- Defines a **Host → Client (1:1) → Server** architecture using UTF-8 JSON-RPC 2.0 to expose Tools, Resources, and Prompts.
- Standard transports: **`stdio`** (local child process, newline-delimited JSON-RPC, logs on `stderr`) and **Streamable HTTP** (remote/multi-client HTTP POST with optional SSE response stream, replacing legacy HTTP+SSE).
- Security principles: tools represent arbitrary code execution; tool annotations are untrusted unless from a trusted server; hosts must obtain explicit user consent, show tool inputs before execution, enforce timeouts, validate schemas, and log usage.

**Relationship with Goose & recommendation:**
- Goose already acts as an MCP client and accepts HTTP/external `mcpServers` inside ACP `session/new` requests.
- **Do not implement a separate MCP client inside Pond initially.** Let Pond serve as the Host-level configuration and user-consent surface (forwarding approved server entries and surfacing `requestPermission` dialogs). Revisit a direct Pond-owned MCP client only if non-Goose engines or standalone MCP tooling require it.

## 8. Portability and Distribution Evaluation

**Platform targets:** Linux and Windows first; macOS deferred for separate verification.

| Platform | Build Dependencies | Runtime Dependencies | Optional External Tools |
| --- | --- | --- | --- |
| **Linux** (primary) | Rust stable, `pkg-config`, `fontconfig`, `wayland`, `libxkbcommon`, `libxcb`, `libxkbcommon-x11`, Vulkan loader | Vulkan ICD driver + Wayland or X11 session; D-Bus/AT-SPI (a11y); Secret Service (if Goose uses keyring) | `goose` binary, Docker Engine (native or Rootless) |
| **Windows** (primary) | Rust MSVC toolchain, VS Build Tools 2022 (C++ workload), CMake | DirectX 11+ / DirectWrite (OS built-in); Windows UI Automation | `goose` binary, Docker Desktop (WSL 2 backend) |
| **macOS** (deferred) | Unverified (Xcode CLI tools expected) | Unverified (Metal / native accessibility expected) | `goose` binary, container runtime (unverified) |

### Distinct Portability Levels

1. **Portable source repository:** Git repo builds cleanly from source on Linux and Windows (minimum target for early milestones).
2. **Portable development environment:** Documented reproducible setup scripts/checklists for toolchain + optional Goose/Docker.
3. **Portable executable:** Compiled standalone Pond binary (plus assets/config) that opens natively without installing Rust, Goose, or Docker (uses `MockEngineAdapter` offline).
4. **Fully self-contained distribution:** Bundled installers with code signing, auto-update, and all external runtimes — **not practical for MVP**, especially for Docker and licensed/platform-specific runtimes.

**Simplest realistic development & lecturer demo setup:** Distribute or build the native Pond executable with built-in `MockEngineAdapter` and `UnavailableSandbox` fallback so offline evaluation works immediately with zero external installs. Live `goose acp` and `docker` activate automatically when detected and configured.

## 9. Sources and Fact vs. Assumption Boundary

### Primary Sources Inspected

All URLs below were verified HTTP `200` on `2026-12-31`. Claims above reflect **documentation-supported capabilities** from these sources, not experimentally executed builds or runtime tests.

- **GPUI (`zed-industries/gpui`, `main` branch, pre-1.0):**
  - [Repository overview](https://github.com/zed-industries/gpui)
  - [Platform features (`gpui_platform`)](https://github.com/zed-industries/gpui/blob/main/crates/gpui_platform/README.md)
  - [Accessibility (`AccessKit`)](https://github.com/zed-industries/gpui/blob/main/docs/src/app/accessibility.md)
- **mlua (`mlua-rs/mlua`, `main` branch):**
  - [Repository & feature flags](https://github.com/mlua-rs/mlua)
  - [Chunk environment & `ChunkMode::Text`](https://github.com/mlua-rs/mlua/blob/main/src/chunk.rs)
- **Goose (`aaif-goose/goose`, `main` branch):**
  - [Custom integrations & ACP](https://github.com/aaif-goose/goose/blob/main/CUSTOM_DISTROS.md)
  - [ACP protocol guide](https://github.com/aaif-goose/goose/blob/main/documentation/docs/oi-kit/acp/index.md)
  - [Configuration & secrets](https://github.com/aaif-goose/goose/blob/main/documentation/docs/guides/config-files.md)
- **Docker (`docs.docker.com`):**
  - [Rootless mode](https://docs.docker.com/engine/security/rootless/)
  - [Resource constraints](https://docs.docker.com/engine/containers/resource_constraints/)
  - [Docker Desktop WSL 2 backend](https://docs.docker.com/desktop/features/wsl/)
- **MCP (specification revision `2026-07-28`):**
  - [Specification & security principles](https://modelcontextprotocol.io/specification/2026-07-28)
  - [Architecture](https://modelcontextprotocol.io/specification/2026-07-28/architecture)
  - [Tools security considerations](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### Experimentally Verified vs. Still Unvalidated

**Experimentally verified (local Linux host checks only):**
- `rustc 1.99.1`, `cargo 1.99.1`, and `Docker 29.10.2` are present locally; `goose` is not installed.
- No GPUI, `mlua`, `goose acp`, Docker sandbox container, or MCP runtime code has been compiled or executed yet.

**Still unvalidated (assumptions / open unknowns):**
- Actual GPUI compilation time, binary size, and Wayland/X11/DirectX rendering behavior on target hardware (Spike A).
- Real-world `goose acp` version stability, streaming latency, cancellation timing, and Windows `stdio` behavior (Spike C).
- Whether `goose` runs reliably with minimal/no keyring inside Pond on headless Linux environments.
- Docker Rootless bind-mount UID/GID ergonomics for workspace edits on Linux and WSL 2 performance on Windows (Spike D).
- Whether Lua scripting adds meaningful user value over declarative TOML/JSON config for early versions (Spike B).
- macOS build, rendering, accessibility, and packaging behavior (deferred).
