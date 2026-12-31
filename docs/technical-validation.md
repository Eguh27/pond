# Pond — Technical Validation

**Status:** Phase 03 — Consolidated Technical Validation (Post-Spikes A–D)

Consolidates primary-source documentation checks and experimental results from Spikes A/A.1, B, C, and D (recorded in [technical-spikes.md](technical-spikes.md)). Formal decisions live in [architecture-decisions.md](architecture-decisions.md).

Evidence labels: **`DOC`** (primary documentation), **`BUILD`** (compilation/static), **`AUTO`** (automated runtime), **`MANUAL`** (human interactive observation), **`BLOCKED`** (environment limitation), **`UNTESTED`** (no direct evidence yet).

## 1. Validation Summary

| Candidate | MVP Status | Verified Result & Key Evidence | Open Gaps / Notes |
| --- | --- | --- | --- |
| **Rust** | **Confirmed Baseline** | Global `rustc 1.99.1`; Spike A required `rustc 1.100.0` (scoped `rust-toolchain.toml`) for `gpui-macros 0.3.0` (`BUILD`). | Windows MSVC toolchain setup unverified (`BLOCKED`). |
| **GPUI** (`gpui 0.3.0` + `gpui_platform 0.3.0`) | **Conditional Go** (`ADR-001`) | Linux Wayland & X11 pass (`AUTO` + partial `MANUAL`: `83–99 ms` first render, `~79.0 MiB` RSS, `442` active crates, `38 MiB` unstripped release binary). | Windows 11 MSVC/DirectX 11 (`BLOCKED`), live AT-SPI2/Orca (`BLOCKED`), empty Wayland `app_id` (fixable in Phase 04). |
| **Lua** (`mlua 0.12.3`, Lua 5.4 `vendored`) | **Deferred** (`ADR-006`) | `35` active crates, `1.7 MiB` release binary, `~60 µs` avg fresh-VM reload, `10/10` tests (`AUTO`); caught `dofile` still exposed under restricted `StdLib`. | Not needed for MVP; GPUI integration & Windows MSVC C build (`UNTESTED`). |
| **Goose / ACP** (`goose 1.64.0`, `agent-client-protocol 5.10.0`) | **Conditional Go** (`ADR-002`) | `87` active crates (`144` locked); live `goose 1.64.0` passed ACP v1 `initialize` + clean exit; `7/7` synthetic ACP v1 tests (`0.09 s`, `AUTO`). | Live Goose LLM streaming/permissions/cancel (`BLOCKED` — no provider key configured); Windows `stdio` (`UNTESTED`). |
| **Docker Sandbox** (`Docker 29.10.2`) | **Excluded from MVP** (`ADR-004`, Historical Research) | Zero external crates, `0.49 s` debug build, `9/9` unit + live container tests (`AUTO`, Spike D `43d0501`). | Excluded from MVP implementation path; preserved as historical research. Rootful daemon trust & shared kernel caveats; Rootless/WSL 2 (`UNTESTED`). |
| **MCP** (`2026-07-28` spec) | **Host Policy Only** (`ADR-005`) | Spec separates Host (consent/policy) from Client (1:1 server); Goose ACP `session/new` accepts `mcpServers` (`DOC`). | No custom Pond MCP client for MVP; delegate execution to active engine ([tool-integration.md](tool-integration.md)). |

## 2. Rust

**Verified facts (`BUILD` / `AUTO`):**
- Global host toolchain is `rustc 1.99.1` / `cargo 1.99.1`; Spike A installed `rustc 1.100.0` locally via `rust-toolchain.toml` without changing the global default.
- `gpui-macros 0.3.0` fails on `1.99.1` with `E0658` (`str::trim_prefix`, unstable prior to `1.100.0`), while crates.io declares `rust_version = None`. Pond must pin `channel = "1.100.0"` (or newer verified stable) in a repo-level `rust-toolchain.toml`.

**Open unknowns:**
- Windows GPUI builds require the MSVC Rust target (`x86_64-pc-windows-msvc`), Visual Studio Build Tools 2022 (Desktop development with C++), and CMake (`DOC`, `BLOCKED` locally).

## 3. GPUI (`zed-industries/gpui`)

**Verified facts (`DOC` + Spike A/A.1 `BUILD`/`AUTO`/`MANUAL`):**
- Standalone Apache-2.0 crates (`gpui 0.3.0`, `gpui_platform 0.3.0`), pre-1.0 with breaking API changes and no MSRV guarantee.
- Linux build/runtime verified on CachyOS + Hyprland (`wayland,x11` features):
  - `442` active Linux unique crates (`645` locked), `5.6 GiB` `target/`, `4m 16s` clean release compile, `598 MiB` debug binary, `38 MiB` unstripped release binary, `10` direct `ldd` shared libs (Vulkan/Wayland loaded dynamically).
  - Warm Wayland startup: `94 ms` (`AUTO`), `99 ms` / `83 ms` (`MANUAL`), `~79.0 MiB` RSS; X11 (XWayland) fallback: `114 ms` (`AUTO`), `~78.7 MiB` RSS.
  - Manual checks confirmed window launch, normal interaction, resize with live viewport dimension update, counter state update, and stability across two launches.
- Minor fixable finding: leaving `WindowOptions.app_id` as `None` produces an empty Wayland `app_id` (`class: ""`). Set an explicit `app_id` in Phase 04.
- API details verified by compilation: `cx.open_window` returns an async `Task<Result<WindowHandle<T>, Error>>`; Rust 2024 `impl IntoElement` helpers require `+ use<>`.
- Accessibility: ships AccessKit adapters (`DOC`). Live AT-SPI2/Orca verification was `BLOCKED` (host `org.a11y.Status.IsEnabled = false`, `orca` not installed), so screen-reader compatibility is **not** claimed.

**Verdict:** Leading native UI framework candidate on Linux (`GO`); overall **CONDITIONAL GO** pending Windows 11 MSVC/DirectX 11 validation and live accessibility checks (`ADR-001`).

## 4. Lua Integration (`mlua-rs/mlua`)

**Verified facts (`DOC` + Spike B `BUILD`/`AUTO`):**
- `mlua 0.12.3` with Lua 5.4 `vendored` + `serde`: `35` active crates (`38` locked), `14.43 s` release build, `1.7 MiB` release binary, `~60 µs` avg fresh-VM reload (`72–75 µs` single warm reload, `+0.7–0.8 MiB` RSS across 100 reloads), `10/10` tests passing.
- **Empirical security catch (`AUTO`):** `Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8, ...)` still exposed base-library `dofile`; explicit `globals.set(..., Value::Nil)` was required for `dofile`, `loadfile`, and `load`.
- **Unproven (`UNTESTED`):** Live GPUI integration (`!Send` VM coordination, file watcher/diff/reconciler) and Windows MSVC C compilation (`cc`).

**Verdict:** **DEFER** for MVP (`ADR-006`). Performance is not the blocker; MVP simply has no validated need to carry a C-compiled scripting runtime and hardening surface. Lua UI widgets are rejected for MVP.

## 5. Goose Integration (`aaif-goose/goose`)

**Verified facts (`DOC` + Spike C `BUILD`/`AUTO`):**
- Local user-approved `goose 1.64.0` installed at `~/.local/bin/goose`. No LLM provider/API key or Ollama server is configured on this host.
- `agent-client-protocol 5.10.0` + `tokio 1.55.1` (`87` active Linux crates / `144` locked, `19.05 s` clean `cargo check`, `0.22 s` incremental).
- **Cross-SDK wire check (`AUTO`):** Live `goose 1.64.0` (which internally uses SDK `2.2.0`) negotiated ACP v1 `initialize` cleanly (`protocol_version=1`, `supports_load_session=true`) and exited with zero lingering processes.
- **Provider readiness split (`AUTO`):** `initialize` succeeds without a provider, whereas `session/new` returns `Internal error: "Failed to resolve provider and model: Configuration value not found: GOOSE_PROVIDER"`. Pond must separate binary/protocol health from provider setup status.
- **Synthetic ACP v1 suite (`AUTO`, `7/7` in `0.09 s`):** Verified streaming thoughts, `ToolCall`/`ToolCallUpdate`, text chunks, `AllowOnce`/`Deny` permission propagation, `session/cancel`, missing binary (`BinaryNotFound`), and abrupt exit (`exit 42`) with bounded `stderr` tail.
- **Dispatch-loop rule (`AUTO`):** Performing async work or waiting on permission replies inline inside `on_receive_request` deadlocks the dispatcher; spawn handler work via `cx.spawn`.
- **Keyring & security (`DOC`):** `config.yaml` ignores embedded API keys; `GOOSE_DISABLE_KEYRING=1` prevents unattended keyring hangs; *"Permission callbacks are not a sandbox."*

**Verdict:** **CONDITIONAL GO** (`ADR-002`). Wrap `goose acp` behind Pond's thin `AgentEngine` contract and pair it with `MockEngineAdapter` for offline deterministic runs. Re-verify live LLM streaming once a provider key is configured and Windows `stdio` once a Windows host is available.

## 6. Docker Sandbox *(Excluded from MVP — Historical Research)*

**Phase 03 disposition (`ADR-004`):** Docker and sandboxing are **excluded from the Pond MVP implementation path**. Pond MVP executes in the user's existing host environment (no OS-level isolation).

**Preserved Spike D findings (`spike/sandbox-lifecycle`, `43d0501`, `AUTO` on `Docker 29.10.2`):**
- Zero external Rust crates (`std::process::Command`), `0.49 s` clean debug build, `5.8 MiB` debug binary, `9/9` unit + live container tests (`3.07 s`).
- Verified non-root `1000:1000`, `--read-only` rootfs, `--network none`, `--cap-drop ALL`, `no-new-privileges`, cgroup v2 flags, workspace persistence after container removal, timeout, external kill (Docker 29.x returned exit code `1` with daemon error prefix rather than `125`), and RAII drop cleanup.
- Caveats documented: shared host kernel (not VM-grade isolation), rootful `docker` group is root-equivalent on the host, Linux Rootless and Windows Docker Desktop/WSL 2 remain `UNTESTED`, and evaluator machines cannot be assumed to have Docker installed.

These findings remain valid historical research if isolated execution is revisited post-MVP.

## 7. MCP (Model Context Protocol)

**Verified facts (`DOC`, specification revision `2026-07-28`):**
- Defines **Host → Client (1:1) → Server** architecture over UTF-8 JSON-RPC 2.0 (`stdio` and Streamable HTTP transports).
- Tools represent arbitrary code execution; annotations are untrusted unless from a trusted server; hosts must obtain explicit user consent showing tool inputs.
- Goose already acts as an MCP client and accepts `mcpServers` in ACP `session/new`.

**MVP decision (`ADR-005`, [tool-integration.md](tool-integration.md)):** Pond acts as the Host policy/config visibility layer and does **not** implement a duplicate MCP client in MVP.

## 8. Portability and Distribution Evaluation

**Platform targets:** Linux and Windows first; macOS deferred for separate verification.

| Platform | Build Dependencies | Runtime Dependencies | User-Managed External Tools |
| --- | --- | --- | --- |
| **Linux** (primary) | Rust `>= 1.100.0`, `pkg-config`, `fontconfig`, `wayland`, `libxkbcommon`, `libxcb`, `libxkbcommon-x11`, Vulkan loader | Vulkan ICD driver + Wayland or X11 session; D-Bus/AT-SPI (a11y); Secret Service (optional for Goose keyring) | `goose` binary + LLM provider (optional; Pond supports explicit Mock mode) |
| **Windows** (primary, `BLOCKED`) | Rust MSVC (`>= 1.100.0`), VS Build Tools 2022 (C++), CMake | DirectX 11+ / DirectWrite; Windows UI Automation | `goose` binary + LLM provider (optional) |
| **macOS** (deferred) | Unverified (Xcode CLI tools expected) | Unverified (Metal / native a11y expected) | `goose` binary + LLM provider (optional) |

### Distinct Portability Levels

1. **Portable source repository:** Builds cleanly from source on Linux (verified) and Windows (`BLOCKED`).
2. **Portable development environment:** Reproducible setup checklist with `rust-toolchain.toml` (`1.100.0`) and optional user-installed `goose`.
3. **Portable executable:** Standalone native Pond binary (`38 MiB` unstripped release measured on Linux for Spike A) that runs offline with explicit `MockEngineAdapter` mode without Rust or Goose installed (`UNTESTED` on a second clean distro).
4. **Fully self-contained distribution:** Bundled installers, code signing, auto-update, and bundled agent runtimes — **out of scope for MVP**.

## 9. Sources and Fact vs. Assumption Boundary

### Primary Sources Inspected

URLs verified HTTP `200` on `2026-12-31`:

- **GPUI (`zed-industries/gpui`, `main`, pre-1.0):** [Repository overview](https://github.com/zed-industries/gpui), [Platform features (`gpui_platform`)](https://github.com/zed-industries/gpui/blob/main/crates/gpui_platform/README.md), [Accessibility (`AccessKit`)](https://github.com/zed-industries/gpui/blob/main/docs/src/app/accessibility.md)
- **mlua (`mlua-rs/mlua`, `main`):** [Repository & feature flags](https://github.com/mlua-rs/mlua), [Chunk environment & `ChunkMode::Text`](https://github.com/mlua-rs/mlua/blob/main/src/chunk.rs)
- **Goose (`aaif-goose/goose`, `main`):** [Custom integrations & ACP](https://github.com/aaif-goose/goose/blob/main/CUSTOM_DISTROS.md), [ACP protocol guide](https://github.com/aaif-goose/goose/blob/main/documentation/docs/oi-kit/acp/index.md), [Configuration & secrets](https://github.com/aaif-goose/goose/blob/main/documentation/docs/guides/config-files.md)
- **Docker (`docs.docker.com`, historical reference):** [Rootless mode](https://docs.docker.com/engine/security/rootless/), [Resource constraints](https://docs.docker.com/engine/containers/resource_constraints/), [Docker Desktop WSL 2 backend](https://docs.docker.com/desktop/features/wsl/)
- **MCP (revision `2026-07-28`):** [Specification & security principles](https://modelcontextprotocol.io/specification/2026-07-28), [Architecture](https://modelcontextprotocol.io/specification/2026-07-28/architecture), [Tools security considerations](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### Experimentally Verified vs. Still Open

- **Verified (`BUILD` / `AUTO` / `MANUAL` on Linux host):** `gpui 0.3.0` on `rustc 1.100.0` (Wayland + X11, manual resize/counter/launch); `mlua 0.12.3` (`dofile` catch, reload metrics); `agent-client-protocol 5.10.0` ↔ `goose 1.64.0` ACP v1 `initialize` + `7/7` synthetic ACP v1 tests; `Docker 29.10.2` Spike D `9/9` tests (historical research).
- **Still open (`BLOCKED` / `UNTESTED`):** Windows 11 MSVC/DirectX 11 build and runtime; live AT-SPI2/Orca and Windows Narrator inspection; live Goose LLM token streaming/tools/cancel (provider not configured); Windows `goose acp` `stdio` lifecycle; clean second-distro Linux binary portability; macOS parity (deferred).
