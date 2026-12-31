# Spike B — Lua Boundary and Extensibility Findings

**Status:** Completed (isolated spike on branch `spike/lua-boundary`, branched directly from `main` `6a0ce6a`; **do not merge into `main`**)

**Overall Verdict:** **DEFER** *(for MVP — use **Option 2: Pure Rust for MVP, Lua configuration later**)*

Embedding Lua 5.4 via `mlua 0.12.3` (`vendored`) is technically fast, tiny (`1.7 MiB` release binary, `~72–75 µs` per fresh-VM reload, `+0.7–0.8 MiB` RSS), and clean to isolate behind Rust-owned state. However, **it adds C-toolchain build complexity, non-trivial security hardening pitfalls (we caught `dofile` still exposed under restricted `StdLib` flags), and schema/maintenance burden with no proven MVP need yet.** Keep Pond MVP pure Rust with declarative static config, and reconsider constrained Lua configuration post-MVP only if concrete user customization demands emerge.

### Evidence Labels

- **`DOC`** — Official documentation or crates.io metadata evidence.
- **`BUILD`** — Compilation or static analysis evidence.
- **`AUTO`** — Automated runtime test or CLI benchmark evidence.
- **`MANUAL`** — Direct human interactive observation.
- **`BLOCKED`** — Environment limitation prevents verification.
- **`UNTESTED`** — No direct evidence collected yet.

## 1. Review of Prior Spikes & Missing Evidence

Reviewed from existing repository docs and completed spike branches (none merged into `main`):

- **Spike A / A.1 (`spike/gpui-native-window`, `4a86987`):** **CONDITIONAL GO** — GPUI `0.3.0` (`GO` on Linux Wayland/X11, `83–114 ms` warm first render, `~79 MiB` RSS, `442` active Linux crates); Windows 11 native build/runtime and live AT-SPI2/Orca accessibility remain `BLOCKED`.
- **Spike C (`spike/agent-adapter`, `4913533`):** **CONDITIONAL GO** — ACP v1 interop verified with live `goose 1.64.0` (`initialize` + clean shutdown); deterministic streaming/permission/cancel/crash verified with synthetic ACP agent (`87` active Linux crates). Live Goose LLM streaming remains `BLOCKED` (no provider key configured).
- **Spike D (`spike/sandbox-lifecycle`, `43d0501`):** **CONDITIONAL GO** — Docker CLI subprocess backend (`0` external crates, `0.49 s` debug build) passed `9/9` unit + live `Docker 29.10.2` tests. Linux Rootless and Windows Docker Desktop/WSL 2 remain `UNTESTED`.

*Key gap relevant to Spike B:* GPUI + Lua runtime wiring was **not** combined in this spike (`UNTESTED`), and Windows MSVC compilation of vendored Lua C sources was **not** tested (`UNTESTED`).

## 2. Selected Lua Runtime & Library Evaluation

| Crate / Runtime | Version / Status | License / MSRV | Evaluation |
| --- | --- | --- | --- |
| **`mlua`** (`lua54` + `vendored` + `serde`) | `0.12.3` (`DOC` / `BUILD`) | MIT / `1.88` | **Selected** — active, high-level safe API, `serde` interop, memory limit, instruction hook, static vendoring. |
| `rlua` | `0.20.1` (`DOC`) | MIT / `1.75` | Wrapper on top of `mlua` itself (`builtin-lua54 = [mlua/lua54, mlua/vendored]`). No reason to add indirection. |
| `piccolo` | `0.3.3` (`DOC`) | MIT / unknown | Pure-Rust stackless Lua VM (eliminates C compiler); smaller ecosystem and pre-1.0. Worth revisiting if C toolchain becomes a blocker. |

**Lua 5.4 vs. LuaJIT vs. Luau (`DOC`):**
- **Lua 5.4 (`vendored`):** Standard modern Lua semantics, predictable memory-limit allocator, straightforward static C compile across platforms via `cc`.
- **LuaJIT:** Faster hot loops, but sticks to Lua 5.1 semantics, carries extra assembly/MSVC build complexity, and is overkill for config/small hooks.
- **Luau:** Offers built-in `sandbox(true)` and `InterruptHandle`, but requires C++17 compilation and is a non-standard dialect.
- **Static (`vendored`) vs. dynamic linking:** Vendoring avoids forcing users to install system `liblua`, at the cost of requiring a C compiler (`cc`) at build time.

## 3. Architectural Approach Comparison

```mermaid
flowchart TD
    subgraph A["Approach A — Pure Rust (MVP Baseline)"]
        A_Core["Rust Core & State"] --> A_UI["GPUI Views & Static Config"]
    end

    subgraph B["Approach B — Rust + Lua Configuration (Post-MVP Candidate)"]
        B_Lua["Lua Config Script (Restricted VM)"] -->|"Validated UiConfig (serde)"| B_Core["Rust Core & State"]
        B_Core --> B_UI["GPUI Views (Rust-owned)"]
    end

    subgraph C["Approach C — Rust + Limited Lua Extensions (Deferred)"]
        C_Core["Rust Core & State"] -->|"Read-only snapshot (pond.*)"| C_Lua["Lua Extension Hook"]
        C_Lua -->|"Validated ExtensionAction"| C_Core
        C_Core --> C_UI["GPUI Views (Rust-owned)"]
    end
```

## 4. Prototype Capabilities & Test Evidence Matrix

| Capability / Test | Evidence | Result | Notes |
| --- | --- | --- | --- |
| `cargo fmt --check`, `cargo check`, `cargo clippy -- -D warnings` | `BUILD` | **PASS** | Zero warnings after propagating `set_hook` `Result`. |
| Valid Lua config loading & Rust validation | `AUTO` | **PASS** | Parsed `UiConfig` (`title`, `initial_view`, `theme`, `layout`, `commands`). |
| Invalid Lua syntax | `AUTO` | **PASS** | Returned `LuaHostError::SyntaxOrRuntime` cleanly. |
| Invalid data types & unknown fields (`deny_unknown_fields`) | `AUTO` | **PASS** | Returned `LuaHostError::InvalidSchema`. |
| Rust semantic validation (bad `#RRGGBB`, width out of `120..=480`) | `AUTO` | **PASS** | Returned `LuaHostError::Validation`. |
| Runtime Lua error (`error(...)`) with traceback | `AUTO` | **PASS** | Returned message + stack trace inside `SyntaxOrRuntime`. |
| Missing script file | `AUTO` | **PASS** | Returned `LuaHostError::MissingScript`. |
| Dynamic reload preserving Rust state (`counter`, `active_view`) | `AUTO` | **PASS** | Preserved state across valid reload and failed reloads. |
| Repeated reloads (`100` consecutive file reloads) | `AUTO` | **PASS** | All `100` succeeded; `counter=7` and `active_view` intact. |
| Error recovery cycle (valid → syntax err → type err → valid) | `AUTO` | **PASS** | Last-known-good config preserved until valid fix applied. |
| Sandbox blocks `os`, `io`, `require`, `dofile`, `loadfile`, `load` | `AUTO` | **PASS** | **Only after explicit `globals.set(..., Nil)`** (see Section 7). |
| Rejects binary bytecode chunk (`ChunkMode::Text`) | `AUTO` | **PASS** | Rejected `\x1bLua\x54...` header. |
| Stops infinite loop (`while true do end`) | `AUTO` | **PASS** | Halted via `200,000` (test: `100,000`) instruction budget hook. |
| Stops excessive memory allocation | `AUTO` | **PASS** | Halted via `set_memory_limit` (`MemoryLimit`). |
| Limited extension API (`on_command` + read-only `pond.*`) | `AUTO` | **PASS** | Returned validated `ExtensionAction` variants applied by Rust. |
| GPUI live view/theme reload integration | `UNTESTED` | **UNTESTED** | GPUI omitted intentionally to isolate boundary cost. |
| Windows MSVC vendored Lua C build | `UNTESTED` | **UNTESTED** | Linux host only. |

## 5. Measured Performance & Dependency Comparison

Single-run observations on Linux `x86_64` (`rustc 1.99.1`), **Measured** unless noted.

| Metric | Spike B (`mlua 0.12.3` + `serde`) | Spike D Pure Rust Baseline *(different workload)* |
| --- | --- | --- |
| External direct crates | `2` (`mlua`, `serde`) | `0` (`std` only) |
| Active Linux unique crates | **`35`** (`38` locked packages) | **`0`** |
| Clean debug build (incl. C compile) | `9.82 s` (initial failed import) / `0.75 s` cached | `0.49 s` |
| Clean release build | `14.43 s` | Not measured |
| Debug binary size | `15 MiB` (`15,583,208` B) | `5.8 MiB` (`5,989,056` B) |
| Release binary size (unstripped) | `1.7 MiB` (`1,703,320` B) | Not measured |
| Cold VM + config parse (`release`) | Run 1: `171 µs`, Run 2: `157 µs` | N/A |
| Warm fresh-VM reload (`release`) | Run 1: `72 µs`, Run 2: `75 µs` | N/A |
| `100` consecutive reloads (`release`) | Run 1: `6.043 ms` (`60.4 µs`/reload), Run 2: `5.490 ms` (`54.9 µs`/reload) | N/A |
| Extension command call (`release`) | Run 1: `117 µs`, Run 2: `82 µs` | N/A |
| RSS delta after `100` reloads | Run 1: `2,996 → 3,712 kB` (`+716 kB`), Run 2: `2,868 → 3,676 kB` (`+808 kB`) | N/A |

*Note:* Spike B and Spike D perform different work; the build/crate comparison simply illustrates the incremental cost of adding `mlua` (`+35` active crates, `+~9.2 MiB` debug binary, C compiler requirement via `cc`, and `luajit-src` metadata pulled by `mlua-sys` even on `lua54`).

## 6. GPUI Integration & Threading Constraints

Omitted intentionally from Spike B; **what remains unproven (`UNTESTED`):**
- **Threading (`!Send`):** Default `mlua::Lua` is `!Send` (unless `mlua/send` is enabled). Creating a disposable VM per reload or keeping Lua on one thread avoids locking issues, matching GPUI's foreground `Entity<T>`/`Context<T>` model — but async scripts interacting with GPUI background tasks need explicit channel boundaries.
- **No automatic UI hot reload:** Even with Lua config reloading in `~60 µs`, GPUI views still require a Rust-owned file watcher, diff/apply step, and `cx.notify()` call. Dynamic *widget trees* (Approach C) would additionally need a custom Rust reconciler duplicating GPUI's own layout/state/AccessKit APIs.
- **Error UI:** Malformed user scripts need non-blocking inline error banners in GPUI rather than crashing or blanking the window.

## 7. Security Limitations

**Embedded Lua is NOT a complete security sandbox.**
- **Empirical catch during Spike B (`AUTO`):** On `mlua 0.12.3`, `Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8, ...)` **still left base-library `dofile` accessible** (our test caught `exposed: dofile`!). We had to explicitly nil out `dofile`, `loadfile`, and `load` via `globals.set(..., Value::Nil)`. Relying on `StdLib` bitflags alone is unsafe.
- Even with restricted globals, `ChunkMode::Text`, `4 MiB` memory limit, and `200,000` instruction hook, Lua runs **in-process** with Pond: C-level interpreter bugs, DoS via exposed Rust functions, or overly permissive host callbacks bypass Lua-level restrictions.
- Real isolation belongs at the OS/container boundary (Spike D), not inside an embedded scripting VM.

## 8. Decision Matrix

| Criterion | Approach A: Pure Rust | Approach B: Rust + Lua Config | Approach C: Rust + Lua Extensions |
| --- | --- | --- | --- |
| Implementation complexity | Low (`GO`) | Medium (`CONDITIONAL GO`) | High (`NO-GO` for MVP) |
| Developer ergonomics | High — full compiler types (`GO`) | Good for power users (`CONDITIONAL GO`) | Mixed — dual-language API (`DEFER`) |
| Runtime overhead | Zero VM overhead (`GO`) | Very low (`~72 µs` reload, `+~0.8 MiB`) (`GO`) | Moderate — marshaling/hooks (`CONDITIONAL GO`) |
| State management | Simple, type-safe (`GO`) | Clean via validated reload (`GO`) | Complex cross-boundary sync (`DEFER`) |
| Debuggability | Full Rust tooling (`GO`) | Needs script line/schema errors (`CONDITIONAL GO`) | Hard — Rust/Lua stack boundary (`NO-GO` for MVP) |
| UI customization | Compile-time / TOML (`CONDITIONAL GO`) | Dynamic themes/layout/keys (`GO`) | Arbitrary widgets/behavior (`CONDITIONAL GO`) |
| Extension flexibility | None at runtime (`DEFER`) | Config & keymaps only (`CONDITIONAL GO`) | High (`CONDITIONAL GO` post-MVP) |
| Cross-platform compatibility | Native Rust (`GO`) | Needs C compiler (`cc`) for vendored (`CONDITIONAL GO`) | Same + harder testing (`DEFER`) |
| Security implications | No script attack surface (`GO`) | Must harden globals explicitly (`CONDITIONAL GO`) | Elevated callback exposure (`NO-GO` for MVP) |
| Dependency footprint | `0` extra crates (`GO`) | `+35` active crates (`CONDITIONAL GO`) | `+35` + watcher/reconciler (`DEFER`) |
| Maintenance burden | Lowest (`GO`) | Moderate (`DEFER` for MVP) | High (`NO-GO` for MVP) |
| **MVP suitability** | **GO** | **DEFER** | **NO-GO** |
| **Post-MVP potential** | Baseline | **CONDITIONAL GO** | **DEFER** |

## 9. Recommendation & Final Verdict

**Selected Option (from Section 10):** **Option 2 — Pure Rust for MVP, Lua configuration later.**

**Final Verdict:** **DEFER** (for MVP; `mlua 0.12.3` + Lua 5.4 `vendored` is viable later if real user demand justifies dynamic configuration).

**Rationale:**
1. The performance of embedded Lua is completely acceptable (`~60 µs` avg fresh-VM reload, `1.7 MiB` release binary), so performance is **not** why it is deferred.
2. Pond's MVP does not yet have a validated user need that plain Rust + declarative TOML/JSON config cannot satisfy — while Lua introduces a C-build dependency, extra schema/validation code, and real sandboxing footguns (evidenced by `dofile` remaining exposed under restricted `StdLib` flags).
3. Keeping `UiConfig`/`AppState` cleanly separated in Rust makes adding Approach B later straightforward without paying its complexity tax during MVP.

**Exact next action:** Consolidate findings across Spikes **A/A.1, B, C, and D** into updated architecture decision recommendations before beginning any production Minimal Prototype implementation. Do not merge `spike/lua-boundary` into `main`.
