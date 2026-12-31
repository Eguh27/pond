# Spike A — GPUI Native Window Findings

**Status:** Completed (isolated spike on branch `spike/gpui-native-window`; **do not merge into `main`**)

**Recommendation:** **CONDITIONAL GO**

GPUI `0.3.0` builds cleanly on Rust `1.100.0`, launches natively on both Linux Wayland and X11 (XWayland) with fast warm startup (`94 ms` to first render on Wayland, `114 ms` on X11) and moderate idle memory (`~79 MiB` RSS), and supports clean state separation and async background updates. Adoption for Pond remains **conditional** on pinning the Rust toolchain (`>= 1.100.0`) and exact GPUI version, verifying a Windows (MSVC + DirectX 11) build/launch, and completing a human interactive/accessibility smoke test.

## 1. Environment

| Item | Observed Value |
| --- | --- |
| OS | CachyOS Linux (rolling, `ID_LIKE=arch`) |
| Kernel | `Linux arch 7.4.0-6-cachyos #1 SMP PREEMPT_DYNAMIC Sat, 26 Dec 2026 14:00:02 +0000 x86_64` |
| GPU | `Intel Corporation Alder Lake-UP3 GT2 [UHD Graphics] (rev 0c)` |
| Vulkan ICDs | `/usr/share/vulkan/icd.d/intel_icd.json`, `intel_hasvk_icd.json` (`vulkaninfo` not installed) |
| Display session | `XDG_SESSION_TYPE=wayland`, `WAYLAND_DISPLAY=wayland-1`, `DISPLAY=:1` (XWayland) |
| Global Rust / Cargo | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` / `cargo 1.99.1 (5f94df478 2026-08-27)` (left unchanged) |
| Spike-local Rust | `rustc 1.100.0 (0ef1bc386 2026-11-09)` via `rust-toolchain.toml` (user-approved) |
| Linux `pkg-config` deps | `fontconfig 2.18.4`, `wayland-client 1.26.0`, `xkbcommon 1.13.3`, `xcb 1.17.0`, `xkbcommon-x11 1.13.3`, `vulkan 1.4.370` (all pre-installed; zero global OS packages installed) |
| GPUI crates | `gpui 0.3.0`, `gpui_platform 0.3.0` (`registry+https://github.com/rust-lang/crates.io-index`, published `2026-12-09`, Apache-2.0, `rust_version = None`) |
| Linux features enabled | `gpui_platform/wayland`, `gpui_platform/x11` (gated via `target.'cfg(target_os = "linux")'`) |
| Windows host / target | **Unavailable** (only `x86_64-unknown-linux-gnu` and Android targets installed) |

## 2. Implementation Summary

All spike code is isolated in `spikes/gpui-native-window/`:

- `rust-toolchain.toml` — pins `channel = "1.100.0"` (`minimal`, `rustfmt`, `clippy`) locally so the global `1.99.1` toolchain remains untouched.
- `Cargo.toml` & `Cargo.lock` — depends only on `gpui = "0.3.0"` and `gpui_platform = "0.3.0"` (Linux `wayland`, `x11`). Zero Lua, Goose, Docker, MCP, database, icon, or UI-kit crates.
- `src/state.rs` — pure-Rust state (`NavSection`, `SpikeState`) with `select_section`, `increment`, `decrement`, `reset_counter`, `tick`, `toggle_simulated_error`, and 4 unit tests independent of GPUI.
- `src/main.rs` — native window titled `Pond — GPUI Spike` (`920×600` initial, `640×420` min, resizable), neutral dark sidebar (`200 px`) with 3 navigation items (`Overview`, `Conversation`, `Settings`), status indicator + heartbeat counter, content area switching views, interactive counter controls, inline simulated error banner toggle, `Tab`/`Shift+Tab`/`Ctrl+Q` key bindings, `Role::Button` + `.aria_label(...)` + `.focus_visible(...)`, non-blocking 1 s background timer (`cx.spawn` + `cx.background_executor().timer`), async `open_window` error logging, first-render metric log, and optional `POND_SPIKE_AUTOCLOSE_MS` for reproducible smoke tests.

## 3. Validation Matrix

| Capability | Documentation | Compiled | Runtime Tested | Result |
| --- | --- | --- | --- | --- |
| Linux Wayland launch & render | Yes | Yes (`1.100.0`) | Yes (automated smoke) | **Pass** — exit `0`, zero stderr, `first_render_ms=94` (warm) |
| Linux X11 (XWayland) fallback | Yes | Yes (`1.100.0`) | Yes (automated smoke) | **Pass** — exit `0`, zero stderr, `first_render_ms=114` |
| Pure-Rust state decoupled from GPUI | Yes | Yes | Yes (`cargo test`) | **Pass** — `4/4` tests passed in `0.00s` |
| Non-blocking background timer (`cx.spawn`) | Yes | Yes | Yes (smoke logs) | **Pass** — ticks incremented (`final_ticks=3` in `3.6s` warm Wayland; `2` in `2.7s` X11) |
| Clean programmatic shutdown (`cx.quit()`) | Yes | Yes | Yes (smoke logs) | **Pass** — clean exit code `0` on both backends |
| Rust `1.99.1` compatibility | Unset MSRV (`None`) | **No (failed)** | No | **Fail** — `gpui-macros 0.3.0` requires `str::trim_prefix` (`1.100.0+`) |
| Interactive mouse clicks (nav, counter, error toggle) | Yes | Yes | **Not performed** | **Untested** — requires human GUI interaction |
| Interactive resize drag & min-size enforcement | Yes | Yes | **Not performed** | **Untested** — requires human GUI interaction |
| Keyboard `Tab`/`Shift+Tab`/`Enter`/`Space`/`Ctrl+Q` | Yes | Yes | **Not performed** | **Untested** — requires human GUI interaction |
| Screen reader (Orca / AT-SPI) announcements | Yes (AccessKit) | Yes | **Not performed** | **Untested** — requires manual screen-reader check |
| Windows MSVC build & DirectX 11 runtime | Yes | **Not tested** | **Not tested** | **Unverified** — no Windows host or toolchain available |
| macOS build & runtime | Yes | Deferred | Deferred | **Deferred** |

## 4. Measurements

All measurements are **Measured** on the single Linux environment described in Section 1 (not benchmark-grade; single-run observations on a rolling Arch-based desktop).

| Metric | Value | Method / Command | Notes & Limitations |
| --- | --- | --- | --- |
| Clean debug build (failed on `1.99.1`) | `136.58 s` (`exit 101`) | Timed `cargo build` (wall clock via Python `time.monotonic()`) | Failed in `gpui-macros 0.3.0` after locking/compiling most crates. |
| Clean debug build (deps on `1.100.0`, failed on `src/main.rs`) | `161.43 s` (`exit 101`) | `cargo clean` + timed `cargo build` | All 644 deps built; failed on 8 `src/main.rs` API/Rust-2024 errors (fixed below). |
| Spike binary debug build (deps cached) | `4.31 s` (`cargo`: `4.24 s`) | Timed `cargo build` | Single crate recompile after fixing `src/main.rs`. |
| Incremental debug build | `6.38 s` (`cargo`: `6.32 s`) | `touch src/main.rs` + timed `cargo build` | Recompiles and relinks `598 MiB` debug binary. |
| Debug binary size | `598 MiB` (`626,183,424` B) | `stat -c%s target/debug/pond-gpui-spike` | Default unoptimized + debuginfo profile. |
| Release build duration (clean release profile) | `256.27 s` (`cargo`: `4m 16s`) | Timed `cargo build --release` | Full optimized compile of `442` active Linux crates. |
| Release binary size (unstripped) | `38 MiB` (`39,841,208` B) | `stat -c%s target/release/pond-gpui-spike` | Default release profile (no `strip`, no LTO tuning). |
| `target/` disk usage (debug + release) | `5.6 GiB` | `du -sh target` | Includes `debug`, `release`, and `clippy` artifacts. |
| Unit tests | `4 passed; 0 failed` (`0.00 s`) | `cargo test` | Pure-Rust `state.rs` tests; no GPUI test harness needed. |
| Wayland cold startup (`first_render_ms`) | `1826 ms` | `POND_SPIKE_AUTOCLOSE_MS=3000 ./target/release/pond-gpui-spike` | First launch after compile; process was in `D` (disk sleep) at `1.5 s` (`VmRSS: 8608 kB`). |
| Wayland warm startup (`first_render_ms`) | `94 ms` | `POND_SPIKE_AUTOCLOSE_MS=3500 ./target/release/pond-gpui-spike` | Warm page cache; `final_ticks=3`, `elapsed_ms=3622`, `exit=0`. |
| Wayland warm idle memory & threads | `VmRSS: 80,940 kB` (~`79.0 MiB`), `VmHWM: 80,940 kB`, `Threads: 27` | `/proc/$PID/status` sampled `2.0 s` after launch | `VmSize: 1,186,028 kB`; reflects idle minimal shell on Intel UHD. |
| X11 (XWayland) startup (`first_render_ms`) | `114 ms` | `WAYLAND_DISPLAY= POND_SPIKE_AUTOCLOSE_MS=2500 ./target/release/pond-gpui-spike` | `final_ticks=2`, `elapsed_ms=2685`, `exit=0`. |
| X11 (XWayland) idle memory & threads | `VmRSS: 80,604 kB` (~`78.7 MiB`), `VmHWM: 80,604 kB`, `Threads: 30` | `/proc/$PID/status` sampled `1.2 s` after launch | `VmSize: 1,203,700 kB`. |
| Total locked packages (`Cargo.lock`) | `645` (`644` external) | `cargo metadata --format-version 1` | Includes platform-gated Windows/macOS/Web crates downloaded by metadata. |
| Active Linux unique crates | `442` | `cargo tree --prefix none \| awk '{print $1, $2}' \| sort -u \| wc -l` | Actual crates resolved for `x86_64-unknown-linux-gnu` with `wayland,x11`. |

## 5. Problems Encountered

1. **Missing MSRV broke build on Rust `1.99.1`:**
   - Error: `error[E0658]: use of unstable library feature 'trim_prefix_suffix'` in `gpui-macros-0.3.0/src/derive_inspector_reflection.rs:169:29` (`line.trim_prefix(' ')`, issue `#142312`).
   - Root cause: `gpui 0.3.0` publishes `rust-version = None` on crates.io, while upstream `zed-industries/gpui`'s `rust-toolchain.toml` pins `channel = "1.100.0"`.
   - Fix: Added user-approved spike-local `rust-toolchain.toml` (`channel = "1.100.0"`), leaving global `1.99.1` untouched.
   - Impact: Confirms Risk `R-01` directly; Pond must always commit a `rust-toolchain.toml` if adopting GPUI.
2. **`gpui 0.3.0` async `open_window` API change vs. older docs/examples:**
   - Error: `E0308: expected Task<Result<WindowHandle<SpikeShell>, Error>>, found Result<_, _>` and `E0373` requiring `move |window, cx|` closure.
   - Fix: Stored `let open_task = cx.open_window(options, move |window, cx| { ... });` and awaited it inside `cx.spawn(...)` to handle `Ok`/`Err` explicitly.
   - Impact: Minor code change, but reinforces Risk `R-01` (pre-1.0 docs lag/churn).
3. **Rust 2024 `impl Trait` lifetime capture rules on helper methods:**
   - Error: `E0499`/`E0502` borrow conflicts when `render_sidebar` and `render_content` returned `impl IntoElement`.
   - Fix: Annotated both helper return types as `impl IntoElement + use<>`.
   - Impact: Clean one-line Rust 2024 idiom; straightforward once known.
4. **Unresolved verification gaps:**
   - Windows MSVC + DirectX 11 build/runtime untested (no Windows machine/target).
   - Manual interactive click/resize/keyboard/screen-reader walkthrough not yet performed.

## 6. Developer Experience Assessment

- **API readability:** Fluent Tailwind-inspired builder style (`div().flex().flex_col().gap_2().bg(...)`) is concise and easy to scan once the mental model clicks.
- **Boilerplate:** Low for a minimal shell (`src/main.rs` is `480` lines including layout, key bindings, metrics, and error handling; `src/state.rs` is `132` lines including tests).
- **Compiler diagnostics:** Clear and actionable (`rustc` directly suggested both `+ use<>` and `move`).
- **Iteration speed:** Slow initial builds (`161 s` debug, `256 s` release), fast inner loop once dependencies are cached (`4.3–6.4 s` incremental debug, `0.97 s` incremental clippy).
- **Component reuse:** Extracting reusable helpers like `action_button` works well, though Rust 2024 requires `+ use<>` on helper methods taking `&mut self` / `&mut Context<Self>`.
- **Unexpected constraints:** Very large transitive dependency graph (`442` active Linux crates, `645` locked, including `wgpu 31`, `cosmic-text`, `resvg`, `ashpd`, `oo7`, `zbus`, `tokio`), plus `5.6 GiB` `target/` footprint and `598 MiB` unstripped debug binary.

## 7. Portability Assessment

- **Linux:** **Verified (automated launch/render/timer/exit)** on CachyOS rolling, kernel `7.4.0`, Intel Alder Lake UHD, both native Wayland (`wayland-1`) and X11 fallback (`DISPLAY=:1`). All 6 `pkg-config` deps were already installed on this dev desktop.
- **Windows:** **Unverified.** No Windows host or MSVC toolchain is available in this environment. Must be validated separately (MSVC + VS Build Tools 2022 C++ + CMake + DirectX 11/DirectWrite) before locking `ADR-01`.
- **macOS:** **Deferred** per Phase 02 plan.

## 8. Distribution Assessment

`ldd target/release/pond-gpui-spike` listed only 10 standard shared libraries:
- `libxcb.so.1`, `libxcb-xkb.so.1`, `libXau.so.6`, `libXdmcp.so.6`
- `libxkbcommon.so.0`, `libxkbcommon-x11.so.0`
- `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `ld-linux-x86-64.so.2`

*(Vulkan and Wayland client libraries are loaded dynamically at runtime rather than direct DT_NEEDED entries — a clean host still needs working Vulkan ICD drivers and a Wayland or X11 session.)*

- **Debug vs. release:** Debug binary (`598 MiB`) is strictly for development; release binary (`38 MiB` unstripped) is realistic to distribute.
- **Portability tiers:**
  - *Successful local execution:* **Verified** on this Linux host.
  - *Portable binary:* Plausible on comparable glibc/X11/Wayland/Vulkan Linux desktops, not yet tested on a second clean distro.
  - *Redistributable package:* Plausible via `.deb`/`.rpm`/AppImage/Flatpak (Linux) and MSI/NSIS/ZIP (Windows, once built).
  - *Fully self-contained installation:* Requires OS Vulkan/GPU drivers (Linux) or DirectX 11+ (Windows); cannot remove OS graphics driver dependency.
- **Blockers remaining:** Older glibc compatibility on Linux (building on latest rolling Arch links against recent glibc), untested Windows packaging, and untested headless/software-Vulkan fallback behavior.

## 9. Maintainability Assessment

A small Pond codebase can reasonably maintain GPUI **if** it enforces strict boundaries:
- Keep all GPUI types/widgets confined to the Presentation layer; keep domain logic in pure Rust (like `src/state.rs`, which tested in `0.00 s` with zero GPUI).
- Pin both `rust-toolchain.toml` and `Cargo.lock` tightly; upgrade GPUI intentionally in isolated branches rather than rolling blindly.
- Avoid third-party GPUI widget libraries until needed so API-churn blast radius stays minimal.
- Expect non-trivial CI build times unless dependency caching is configured (`~4m 16s` release build on this machine).

## 10. Evidence

Key outputs captured during Spike A:
- `rustc 1.99.1` failure: `error[E0658]: use of unstable library feature 'trim_prefix_suffix'` (`gpui-macros-0.3.0/src/derive_inspector_reflection.rs:169:29`).
- `cargo info gpui`: `version: 0.3.0`, `rust-version: unknown`, `license: Apache-2.0`.
- Upstream `zed-industries/gpui` `rust-toolchain.toml`: `channel = "1.100.0"`.
- Verification passing on `rustc 1.100.0`:
  - `cargo fmt --check` → exit `0`
  - `cargo check` → exit `0`
  - `cargo clippy --all-targets -- -D warnings` → exit `0` (`0.97s` incremental)
  - `cargo test` → `4 passed; 0 failed; finished in 0.00s`
- Wayland warm smoke test: `[spike-metric] first_render_ms=94`, `[spike-metric] final_ticks=3 elapsed_ms=3622`, `VmRSS: 80940 kB`, `Threads: 27`, exit `0`, empty `stderr`.
- X11 (XWayland) smoke test: `[spike-metric] first_render_ms=114`, `[spike-metric] final_ticks=2 elapsed_ms=2685`, `VmRSS: 80604 kB`, `Threads: 30`, exit `0`, empty `stderr`.
- No screenshots were captured (no screenshot automation invoked; do not claim visual pixel review).
- Primary sources: [zed-industries/gpui](https://github.com/zed-industries/gpui), [gpui_platform README](https://github.com/zed-industries/gpui/blob/main/crates/gpui_platform/README.md), [GPUI Accessibility docs](https://github.com/zed-industries/gpui/blob/main/docs/src/app/accessibility.md).

## 11. Decision Criteria

| Criterion | Assessment |
| --- | --- |
| Native desktop experience | **Strong** — standalone native Wayland/X11 window, ~`94 ms` warm first render, ~`79 MiB` idle RSS, no browser runtime. |
| Linux feasibility | **Good (automated smoke verified)** — builds and runs cleanly on Wayland and X11; needs human interactive + clean-distro check. |
| Windows feasibility | **Unverified** — no Windows host/MSVC toolchain available; must be tested before committing. |
| Application state management | **Strong** — pure-Rust state (`src/state.rs`) decoupled cleanly from GPUI `Entity<T>` and testable independently. |
| Component composition | **Good** — fluent builder API and helper functions work well; Rust 2024 requires explicit `+ use<>` capture annotations. |
| Performance potential | **Strong** — GPU-accelerated, non-blocking `cx.spawn` background executor, fast warm startup and moderate RSS. |
| Developer ergonomics | **Mixed** — clean API and good compiler messages, offset by undocumented `0.3.0` async `open_window` churn and slow first builds. |
| Dependency complexity | **Heavy** — `442` active Linux crates (`645` locked), `5.6 GiB` `target/`, `598 MiB` debug binary, `38 MiB` unstripped release binary. |
| Distribution feasibility | **Moderate** — small direct `ldd` list, but requires OS Vulkan/Wayland/X11 drivers and glibc targeting care on Linux; Windows untested. |
| Long-term maintainability | **Moderate (with discipline)** — viable with pinned `rust-toolchain.toml`, `Cargo.lock`, and strict Presentation/Core boundary. |
| Accessibility considerations | **Promising (untested at runtime)** — native AccessKit roles/labels/`focus_visible` compiled cleanly; Orca/Narrator check still required. |

## 12. Architectural Recommendation

**CONDITIONAL GO** for Rust + GPUI (`ADR-01`).

Conditions to satisfy before locking GPUI for Pond production architecture:
1. Pin `rust-toolchain.toml` (`>= 1.100.0`) and `Cargo.lock` (`gpui 0.3.0` / `gpui_platform 0.3.0`) explicitly.
2. Perform a brief human interactive verification of this spike on Linux (clicking nav/counter/error toggle, resizing to min bounds, `Tab`/`Enter`/`Space`/`Ctrl+Q`, and optional Orca check).
3. Validate build and launch on **Windows (MSVC + DirectX 11)**.

*(If Windows validation or pre-1.0 churn later becomes unacceptable, alternative native Rust UI frameworks such as `iced` or `slint` can be evaluated in a separate spike — do not start one automatically.)*
