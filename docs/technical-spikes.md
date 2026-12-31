# Pond — Technical Spikes

**Status:** Phase 03 — Completed Spike Ledger & Governance

Tracks the four isolated technical spikes completed after Phase 02. All spike branches remain unmerged and isolated from `main` so exploratory code never silently becomes production code.

## Governance and Isolation Rules

Per [engineering-rules.md](engineering-rules.md):
- Each spike runs on its own isolated branch (e.g., `spike/gpui-native-window`) under `spikes/<name>/`.
- Spikes are an explicit TDD exception and must **never** be silently merged or promoted into production code.
- Validated learnings enter production through [architecture-decisions.md](architecture-decisions.md) and clean TDD implementation ([phase-04-plan.md](phase-04-plan.md)).

## Completed Spike Verification Ledger

| Spike | Branch | Commit(s) | Verdict | MVP Disposition | Report Location (on Spike Branch) |
| --- | --- | --- | --- | --- | --- |
| **Spike A / A.1** — Native Window (`GPUI`) | `spike/gpui-native-window` | `7a30075` → `4a869872c7dc951131cbaf05a8efb809f54f3718` | **CONDITIONAL GO** *(Linux `GO`; Windows & live a11y `BLOCKED`)* | Proceed with conditions (`ADR-001`) | `spikes/gpui-native-window/FINDINGS.md` |
| **Spike B** — Lua Boundary (`mlua`) | `spike/lua-boundary` | `72db13fa28639fb2b2177b0e3003cd872302b981` | **DEFER** *(Pure Rust `GO`; Lua config `DEFER`; Lua UI `NO-GO`)* | Deferred from MVP (`ADR-006`) | `spikes/lua-boundary/FINDINGS.md` |
| **Spike C** — Agent Adapter (`ACP` / `Goose`) | `spike/agent-adapter` | `491353304657ba6fc6de9ae0686742e49652a2b5` | **CONDITIONAL GO** *(live LLM streaming `BLOCKED`)* | Proceed with conditions (`ADR-002`) | `spikes/agent-adapter/FINDINGS.md` |
| **Spike D** — Sandbox Lifecycle (`Docker`) | `spike/sandbox-lifecycle` | `43d0501e96980b82139e81d7ec930b53bf94c34a` | **CONDITIONAL GO** *(technical validation)* | **Excluded from MVP** — preserved as historical research (`ADR-004`) | `spikes/sandbox-lifecycle/FINDINGS.md` |

*Note:* Spike report files live on their respective unmerged spike branches (inspect via `git show <branch>:<path>`).

```mermaid
flowchart LR
    A["Spike A/A.1: GPUI (CONDITIONAL GO)"]
    C["Spike C: ACP / Goose (CONDITIONAL GO)"]
    B["Spike B: Lua (DEFER)"]
    D["Spike D: Docker (CONDITIONAL GO - Historical)"]

    A --> P4["Phase 04 MVP Slice"]
    C --> P4
    B -.->|"Deferred post-MVP"| Post["Post-MVP Candidates"]
    D -.->|"Excluded from MVP"| Post
```

---

### Spike A / A.1 — Native Window (`GPUI`)

- **Status:** Completed (`spike/gpui-native-window`, `7a30075` → `4a869872c7dc951131cbaf05a8efb809f54f3718`).
- **Hypothesis:** A minimal `gpui` + `gpui_platform` binary compiles and opens a responsive, keyboard-navigable native window on Linux (Wayland/X11 + Vulkan) and Windows (MSVC + DirectX 11).
- **Verified outcome:**
  - **Linux (`GO`):** `gpui 0.3.0` + `gpui_platform 0.3.0` compiled on `rustc 1.100.0` (`442` active crates, `645` locked, `4m 16s` release build, `38 MiB` unstripped release binary, `5.6 GiB` `target/`). Warm Wayland startup `94 ms` (`AUTO`), `99 ms` / `83 ms` (`MANUAL`, `~79.0 MiB` RSS); X11 fallback `114 ms` (`AUTO`); `4/4` pure-Rust state tests passed. Manual Hyprland runs confirmed window launch, interaction, resize with live viewport dimension update, and counter updates.
  - **Caught issues:** `gpui-macros 0.3.0` requires `rustc >= 1.100.0` (`str::trim_prefix` fails on `1.99.1`); default `WindowOptions.app_id = None` leaves Wayland `app_id` empty (`class: ""`).
- **Open gaps:** Windows 11 MSVC/DirectX 11 (`BLOCKED` — no host/VM), live AT-SPI2/Orca (`BLOCKED` — host a11y disabled, `orca` absent), individual nav/error/keyboard shortcut manual checks (`UNTESTED`), clean second-distro Linux check (`UNTESTED`).
- **Cleanup:** Spike branch pushed and kept unmerged; `main` untouched.

---

### Spike B — Lua Boundary (`mlua`)

- **Status:** Completed (`spike/lua-boundary`, `72db13fa28639fb2b2177b0e3003cd872302b981`).
- **Hypothesis:** `mlua` can execute a constrained configuration/hook script safely without exposing host filesystem/process access or destabilizing the host app.
- **Verified outcome:**
  - **Verdict: `DEFER` for MVP** (Approach A Pure Rust `GO`, Approach B Lua config `DEFER` / post-MVP `CONDITIONAL GO`, Approach C Lua UI/extensions `NO-GO` for MVP).
  - `mlua 0.12.3` (Lua 5.4 `vendored` + `serde`): `35` active crates (`38` locked), `14.43 s` release build, `1.7 MiB` release binary, `~60 µs` avg fresh-VM reload (`72–75 µs` single warm reload, `+0.7–0.8 MiB` RSS across 100 reloads), `10/10` tests passed.
  - **Empirical security catch:** `Lua::new_with(StdLib::TABLE | STRING | MATH | UTF8, ...)` still left `dofile` reachable until `dofile`, `loadfile`, and `load` were explicitly set to `Value::Nil`.
- **Open gaps:** Live GPUI integration (`!Send` VM, file watcher/reconciler) and Windows MSVC C build (`UNTESTED`).
- **Cleanup:** Spike branch pushed and kept unmerged; `mlua` is not added to `main`.

---

### Spike C — Agent Adapter (`ACP` / `goose acp`)

- **Status:** Completed (`spike/agent-adapter`, `491353304657ba6fc6de9ae0686742e49652a2b5`).
- **Hypothesis:** Pond can drive `goose acp` as a managed subprocess over `stdio` behind a thin engine-independent `AgentEngine` contract.
- **Verified outcome:**
  - **Verdict: `CONDITIONAL GO`.** `agent-client-protocol 5.10.0` + `tokio 1.55.1` (`87` active crates, `144` locked, `19.05 s` clean `cargo check`).
  - Live `goose 1.64.0` (internal SDK `2.2.0`) negotiated ACP v1 `initialize` (`protocol_version=1`, `supports_load_session=true`) and shut down cleanly with zero lingering processes.
  - `7/7` synthetic ACP v1 `stdio` tests passed in `0.09 s` (thoughts, tool calls/updates, text chunks, `AllowOnce`/`Deny` permissions, `session/cancel`, `BinaryNotFound`, abrupt `exit 42` with `stderr` tail).
  - **Key implementation findings:** `session/new` fails with `Configuration value not found: GOOSE_PROVIDER` when unconfigured (separate health probe from provider readiness); async/permission work inside `on_receive_request` deadlocks unless spawned via `cx.spawn`; set `GOOSE_DISABLE_KEYRING=1` for unattended sessions (`DOC`).
- **Open gaps:** Live Goose LLM token streaming/tools/cancel (`BLOCKED` — no provider/API key configured on host) and Windows `stdio` lifecycle (`UNTESTED`).
- **Cleanup:** Spike branch pushed and kept unmerged; `main` untouched.

---

### Spike D — Sandbox Lifecycle (`Docker`) *(Historical Research — Excluded from MVP)*

- **Status:** Completed (`spike/sandbox-lifecycle`, `43d0501e96980b82139e81d7ec930b53bf94c34a`).
- **MVP disposition:** **Excluded from MVP** by explicit Phase 03 user decision (`ADR-004`). Preserved intact as historical technical research — not deleted or invalidated.
- **Hypothesis:** A thin `SandboxBackend` can detect Docker availability, run a constrained disposable workspace container, persist workspace files independently of container lifetime, and clean up deterministically.
- **Verified outcome:**
  - **Technical verdict: `CONDITIONAL GO`.** Zero external Rust crates (`std::process::Command`), `0.49 s` debug build, `5.8 MiB` debug binary, `9/9` unit + live `Docker 29.10.2` tests (`3.07 s`).
  - Verified non-root `1000:1000`, `--read-only` rootfs, `--network none`, `--cap-drop ALL`, `no-new-privileges`, cgroup v2 flags, workspace persistence, timeout, external kill (Docker 29.x exit code `1` with daemon error prefix), and RAII cleanup.
  - Documented rootful daemon trust (`docker` group = root-equivalent), shared host kernel limitation, and evaluator availability risks.
- **Open gaps (if revisited post-MVP):** Linux Rootless mode and Windows Docker Desktop/WSL 2 (`UNTESTED`).
- **Cleanup:** Spike branch pushed and kept unmerged as historical reference; no Docker code enters MVP.
