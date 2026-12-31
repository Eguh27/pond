# Spike A & A.1 — GPUI Native Window Findings

**Status:** Completed (isolated spike on branch `spike/gpui-native-window`; **do not merge into `main`**)

### Verdict Summary

- **Linux:** **GO** *(native Wayland + X11 launch, `AUTO` + partial `MANUAL` interactive checks pass; minor controls, keyboard shortcuts, and live AT-SPI2/Orca checks remain `UNTESTED`/`BLOCKED`)*
- **Windows:** **BLOCKED** *(no genuine Windows host, VM, or MSVC toolchain available — evidence gap, not a proven GPUI defect)*
- **Overall:** **CONDITIONAL GO** — GPUI `0.3.0` is sufficiently validated on Linux to remain Pond's **leading UI framework candidate**, pending native Windows build/runtime verification and remaining keyboard/accessibility checks before locking `ADR-01`.

### Evidence Labels

- **`DOC`** — Documentation or source inspection evidence.
- **`BUILD`** — Successful compilation / static check.
- **`AUTO`** — Automated runtime test or scripted execution.
- **`MANUAL`** — Direct human interactive observation.
- **`UNTESTED`** — No direct evidence collected yet.
- **`BLOCKED`** — Environment limitation prevents verification.

## 1. Environment

| Item | Observed Value |
| --- | --- |
| OS | CachyOS Linux (rolling, `ID_LIKE=arch`) |
| Kernel | `Linux arch 7.4.0-6-cachyos #1 SMP PREEMPT_DYNAMIC Sat, 26 Dec 2026 14:00:02 +0000 x86_64` |
| Desktop compositor | `Hyprland 0.57.2` (`v0.57.2`, `XDG_CURRENT_DESKTOP=Hyprland`, `DESKTOP_SESSION=hyprland`) |
| GPU | `Intel Corporation Alder Lake-UP3 GT2 [UHD Graphics] (rev 0c)` |
| Vulkan ICDs | `/usr/share/vulkan/icd.d/intel_icd.json`, `intel_hasvk_icd.json` (`vulkaninfo` not installed) |
| Display session | `XDG_SESSION_TYPE=wayland`, `WAYLAND_DISPLAY=wayland-1`, `DISPLAY=:1` (XWayland) |
| Accessibility bus | `org.a11y.Bus` running (`at-spi-bus-launcher`), `org.a11y.Status.IsEnabled = false`; `gi.Atspi` available; `orca` not installed |
| Global Rust / Cargo | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` / `cargo 1.99.1 (5f94df478 2026-08-27)` (left unchanged) |
| Spike-local Rust | `rustc 1.100.0 (0ef1bc386 2026-11-09)` / `cargo 1.100.0 (3acc79c0c 2026-11-05)` via `rust-toolchain.toml` (user-approved) |
| Linux `pkg-config` deps | `fontconfig 2.18.4`, `wayland-client 1.26.0`, `xkbcommon 1.13.3`, `xcb 1.17.0`, `xkbcommon-x11 1.13.3`, `vulkan 1.4.370` (all pre-installed; zero global OS packages installed) |
| GPUI crates | `gpui 0.3.0`, `gpui_platform 0.3.0` (`registry+https://github.com/rust-lang/crates.io-index`, published `2026-12-09`, Apache-2.0, `rust_version = None`) |
| Linux features enabled | `gpui_platform/wayland`, `gpui_platform/x11` (gated via `target.'cfg(target_os = "linux")'`) |
| Windows host / VM / target | **Unavailable** (`virsh`, `VBoxManage`, `qemu-system-x86_64` absent; only Linux and Android Rust targets installed) |

## 2. Implementation Summary

All spike code is isolated in `spikes/gpui-native-window/` (no changes were made to spike source or Cargo files during Spike A.1):

- `rust-toolchain.toml` — pins `channel = "1.100.0"` (`minimal`, `rustfmt`, `clippy`) locally so the global `1.99.1` toolchain remains untouched.
- `Cargo.toml` & `Cargo.lock` — depends only on `gpui = "0.3.0"` and `gpui_platform = "0.3.0"` (Linux `wayland`, `x11`). Zero Lua, Goose, Docker, MCP, database, icon, or UI-kit crates.
- `src/state.rs` (`132` lines) — pure-Rust state (`NavSection`, `SpikeState`) with `select_section`, `increment`, `decrement`, `reset_counter`, `tick`, `toggle_simulated_error`, and 4 unit tests independent of GPUI.
- `src/main.rs` (`480` lines) — native window titled `Pond — GPUI Spike` (`920×600` initial, `640×420` min, resizable), neutral dark sidebar (`200 px`) with 3 navigation items (`Overview`, `Conversation`, `Settings`), status indicator + heartbeat counter, content area switching views, interactive counter controls, inline simulated error banner toggle, `Tab`/`Shift+Tab`/`Ctrl+Q` key bindings, `Role::Button` + `.aria_label(...)` + `.focus_visible(...)`, non-blocking 1 s background timer (`cx.spawn` + `cx.background_executor().timer`), async `open_window` error logging, first-render metric log, and optional `POND_SPIKE_AUTOCLOSE_MS` for reproducible smoke tests.

## 3. Validation Matrix

Individual controls, shortcuts, and platforms are tracked separately — passing one check does **not** imply others passed.

| Capability / Check | Evidence | Result | Notes |
| --- | --- | --- | --- |
| Linux desktop window launch (2 manual runs) | `MANUAL` | **PASS** | Opened on CachyOS + Hyprland (`first_render_ms=99`, `first_render_ms=83`). |
| General interactive behavior on desktop | `MANUAL` | **PASS** | Behaved normally during observed interaction. |
| Interactive window resizing | `MANUAL` | **PASS** | Resizing worked without observed visual or stability issues. |
| Viewport dimension widget live update | `MANUAL` | **PASS** | Updated accurately when resizing window. |
| Counter state update | `MANUAL` | **PASS** | Counter updated correctly during manual interaction. |
| Visual / stability issues during observed use | `MANUAL` | **PASS** | No visual or stability issues noticed during observed interactions. |
| Native Wayland client registration (Hyprland) | `AUTO` | **PASS** | `hyprctl clients -j` confirmed `xwayland: false`, `mapped: true`, `visible: true`, `acceptsInput: true`, `title: "Pond — GPUI Spike"`, `first_render_ms=113`, `final_ticks=5`, exit `0`. |
| Linux Wayland cold/warm smoke launch | `AUTO` | **PASS** | Cold `first_render_ms=1826`, warm `first_render_ms=94`, `~79.0 MiB` RSS, exit `0`, empty `stderr`. |
| Linux X11 (XWayland) fallback smoke launch | `AUTO` | **PASS** | `first_render_ms=114`, `~78.7 MiB` RSS, exit `0`, empty `stderr`. |
| Pure-Rust state decoupled from GPUI | `BUILD` / `AUTO` | **PASS** | `cargo test`: `4/4` unit tests passed in `0.00 s`. |
| Non-blocking background timer (`cx.spawn`) | `AUTO` | **PASS** | Ticks incremented cleanly (`final_ticks=3` in `3.6 s` warm Wayland; `2` in `2.7 s` X11; `5` in `6.15 s` Hyprland). |
| Clean programmatic shutdown (`cx.quit()`) | `AUTO` | **PASS** | Exited `0` cleanly on Wayland and X11. |
| Rust `1.99.1` compatibility | `BUILD` | **FAIL** | `gpui-macros 0.3.0` fails with `E0658` (`str::trim_prefix`, requires `1.100.0+`). |
| Individual nav switches (`Overview`, `Conversation`, `Settings`) | `UNTESTED` | **UNTESTED** | Not individually reported during manual test. |
| Individual counter `-` / `Reset` controls | `UNTESTED` | **UNTESTED** | General counter update passed (`MANUAL`); individual `-`/`Reset` controls not separately confirmed. |
| Settings `Simulate Error` / `Clear Error` banner | `UNTESTED` | **UNTESTED** | Not individually reported during manual test. |
| Keyboard `Tab` / `Shift+Tab` focus ring | `UNTESTED` | **UNTESTED** | Compiled (`BUILD`); not individually tested by user. |
| Keyboard `Enter` / `Space` activation | `UNTESTED` | **UNTESTED** | Compiled (`BUILD`); not individually tested by user. |
| Keyboard `Ctrl+Q` quit | `UNTESTED` | **UNTESTED** | Compiled (`BUILD`); not individually tested by user. |
| Minimum window size (`640×420`) enforcement | `UNTESTED` | **UNTESTED** | Resizing passed (`MANUAL`), but min-size clamp boundary was not specifically tested. |
| Linux AccessKit / AT-SPI2 adapter wiring | `DOC` / `BUILD` | **PASS (wiring only)** | `gpui_platform_linux 0.3.0` wires `accesskit_unix::Adapter` on both Wayland and X11 (`a11y_init`, `a11y_tree_update`). |
| Live AT-SPI2 tree / Orca screen-reader check | `BLOCKED` | **BLOCKED** | Host has `org.a11y.Status.IsEnabled = false` and `orca` is not installed; `gi.Atspi` saw `0` matching apps without altering host settings. |
| Windows 11 MSVC build | `BLOCKED` | **BLOCKED** | No Windows host, VM, or MSVC target available in this environment. |
| Windows 11 native DirectX 11 runtime | `BLOCKED` | **BLOCKED** | No Windows host available (Wine/cross-compile would not prove native compatibility). |
| macOS build & runtime | `DOC` | **Deferred** | Deferred per Phase 02 plan. |

## 4. Measurements

Single-run observations on the Linux host in Section 1 (not benchmark-grade).

| Metric | Value | Evidence | Method / Command | Notes & Limitations |
| --- | --- | --- | --- | --- |
| Manual launch Run 1 (`first_render_ms`) | `99 ms` | `MANUAL` | `./target/release/pond-gpui-spike` | Live Hyprland desktop, warm page cache. |
| Manual launch Run 2 (`first_render_ms`) | `83 ms` | `MANUAL` | `./target/release/pond-gpui-spike` | Live Hyprland desktop, warm page cache. |
| Hyprland automated check (`first_render_ms`) | `113 ms` | `AUTO` | `POND_SPIKE_AUTOCLOSE_MS=6000 ./target/release/pond-gpui-spike` | `final_ticks=5`, `elapsed_ms=6152`, exit `0`. |
| Wayland cold startup (`first_render_ms`) | `1826 ms` | `AUTO` | `POND_SPIKE_AUTOCLOSE_MS=3000 ./target/release/pond-gpui-spike` | First launch after build; `D` disk-sleep paging at `1.5 s` (`VmRSS: 8,608 kB`). |
| Wayland warm startup (`first_render_ms`) | `94 ms` | `AUTO` | `POND_SPIKE_AUTOCLOSE_MS=3500 ./target/release/pond-gpui-spike` | `final_ticks=3`, `elapsed_ms=3622`, exit `0`. |
| Wayland warm idle memory & threads | `VmRSS: 80,940 kB` (~`79.0 MiB`), `Threads: 27` | `AUTO` | `/proc/$PID/status` at `2.0 s` | `VmHWM: 80,940 kB`, `VmSize: 1,186,028 kB`. |
| X11 (XWayland) startup (`first_render_ms`) | `114 ms` | `AUTO` | `WAYLAND_DISPLAY= POND_SPIKE_AUTOCLOSE_MS=2500 ./target/release/pond-gpui-spike` | `final_ticks=2`, `elapsed_ms=2685`, exit `0`. |
| X11 (XWayland) idle memory & threads | `VmRSS: 80,604 kB` (~`78.7 MiB`), `Threads: 30` | `AUTO` | `/proc/$PID/status` at `1.2 s` | `VmHWM: 80,604 kB`, `VmSize: 1,203,700 kB`. |
| Clean debug build (failed on `1.99.1`) | `136.58 s` (`exit 101`) | `BUILD` | Timed `cargo build` | Failed in `gpui-macros 0.3.0`. |
| Clean debug build (deps on `1.100.0`, failed on `src/main.rs`) | `161.43 s` (`exit 101`) | `BUILD` | `cargo clean` + timed `cargo build` | All `644` deps built; fixed 8 API/Rust-2024 errors. |
| Spike binary debug build (deps cached) | `4.31 s` (`cargo`: `4.24 s`) | `BUILD` | Timed `cargo build` | Single crate recompile. |
| Incremental debug build | `6.38 s` (`cargo`: `6.32 s`) | `BUILD` | `touch src/main.rs` + timed `cargo build` | Recompiles and relinks `598 MiB` debug binary. |
| Release build duration (clean release profile) | `256.27 s` (`cargo`: `4m 16s`) | `BUILD` | Timed `cargo build --release` | Full optimized compile of `442` active Linux crates. |
| Debug binary size | `598 MiB` (`626,183,424` B) | `BUILD` | `stat -c%s target/debug/pond-gpui-spike` | Unoptimized + debuginfo. |
| Release binary size (unstripped) | `38 MiB` (`39,841,208` B) | `BUILD` | `stat -c%s target/release/pond-gpui-spike` | Default release profile (no `strip`, no LTO tuning). |
| `target/` disk usage | `5.6 GiB` | `BUILD` | `du -sh target` | Includes `debug`, `release`, and `clippy` artifacts. |
| Unit tests | `4 passed; 0 failed` (`0.00 s`) | `AUTO` | `cargo test` | Pure-Rust `state.rs` tests. |
| Locked packages (`Cargo.lock`) | `645` (`644` external) | `BUILD` | `cargo metadata --format-version 1` | Includes platform-gated Windows/macOS/Web crates. |
| Active Linux unique crates | `442` | `BUILD` | `cargo tree --prefix none \| awk '{print $1, $2}' \| sort -u \| wc -l` | `x86_64-unknown-linux-gnu` with `wayland,x11`. |

## 5. Problems Encountered & Finding Classification

### Framework / Toolchain Limitations (GPUI `0.3.0`)
1. **Unset MSRV broke compilation on Rust `1.99.1`:** `gpui-macros 0.3.0` uses `line.trim_prefix(' ')` (issue `#142312`, `E0658`), while crates.io lists `rust_version = None`. Upstream `zed-industries/gpui` pins `1.100.0`. Mitigated by spike-local `rust-toolchain.toml` (`channel = "1.100.0"`). Confirms Risk `R-01`.
2. **Async `open_window` API churn vs. older docs:** `cx.open_window(...)` returns `Task<Result<WindowHandle<T>, Error>>` requiring a `move` closure and async awaiting inside `cx.spawn`.
3. **Heavy dependency/build footprint:** `442` active Linux crates (`645` locked), `5.6 GiB` `target/`, `4m 16s` release compile, `598 MiB` debug binary, `38 MiB` unstripped release binary.

### Separate Fixable Application Findings (Not GPUI Blockers)
1. **Empty Wayland `app_id` (`class: ""`):** `hyprctl clients -j` reported `"class": ""` and `"initialClass": ""` because `WindowOptions.app_id` defaulted to `None` in `src/main.rs`. **Fixable in one line** (e.g., setting `app_id: Some("dev.pond.spike".into())` for proper desktop entry/compositor rules). Intentionally left unmodified during Spike A.1.
2. **Rust 2024 `impl Trait` lifetime capture:** Helper methods returning `impl IntoElement` needed `+ use<>` to avoid borrow conflicts (`E0499`/`E0502`). Standard Rust 2024 idiom.

### Environment Limitations (Not GPUI Defects)
1. **Accessibility inspection `BLOCKED` on host:** `org.a11y.Status.IsEnabled` is `false` and `orca` is not installed on this desktop, so live AT-SPI2 inspection could not observe the app tree without changing user host settings.
2. **Windows validation `BLOCKED`:** No Windows host, VM (`virsh`/`VBoxManage`/`qemu`), or MSVC toolchain is accessible from this Linux environment.

## 6. Dependency & Feature Footprint Audit

Inspected via `cargo tree --depth 2 -e features` and `cargo metadata --format-version 1` (no dependencies modified):

- `gpui 0.3.0`: `['default', 'font-kit', 'wayland', 'windows-manifest', 'x11']`
- `gpui_platform 0.3.0`: `['default', 'multithreaded', 'wayland', 'x11']`
- `gpui_platform_linux 0.3.0`: `['as-raw-xcb-connection', 'ashpd', 'calloop-wayland-source', 'filedescriptor', 'gpui_renderer_wgpu', 'open', 'wayland', 'wayland-backend', 'wayland-client', 'wayland-cursor', 'wayland-protocols', 'wayland-protocols-plasma', 'wayland-protocols-wlr', 'x11', 'x11rb', 'xim', 'xkbcommon']`
- `gpui_renderer_wgpu 0.3.0`: `['default', 'font-kit']`

**Assessment:**
- Keep **both** `wayland` and `x11` enabled on Linux for desktop compatibility across compositors and XWayland/X11 sessions.
- Non-Linux default features (`windows-manifest` on Windows, `multithreaded` on `gpui_platform_web`) are harmless on Linux; disabling default features later is only a minor hygiene candidate and will **not** materially reduce the `wgpu 31`, `cosmic-text`, `resvg`, `zbus`, `ashpd`, and `accesskit_unix` core footprint.
- No broad dependency reductions or upgrades are justified during Spike A.1.

## 7. Developer Experience Assessment

- Fluent Tailwind-inspired layout API (`div().flex().gap_2().bg(...)`) is readable and concise.
- Minimal boilerplate for a small shell (`src/main.rs`: `480` lines; `src/state.rs`: `132` lines including tests).
- Strong compiler diagnostics; fast inner-loop incremental rebuilds (`4.3–6.4 s` debug, `0.97 s` clippy) after slow initial dependency compilation (`161 s` debug, `256 s` release).
- Pure-Rust domain/state logic decouples cleanly from GPUI entities for `0.00 s` unit testing.

## 8. Portability, Reproducibility & Windows Validation Guide

### Environment Tiers Distinguished

| Tier | Status | Notes |
| --- | --- | --- |
| Current dev host (CachyOS + Hyprland) | `BUILD` / `AUTO` / partial `MANUAL` | Verified cleanly with pre-installed system libs and spike-local Rust `1.100.0`. |
| Clean Linux environment (fresh distro) | `UNTESTED` | Not tested on a second clean distro; glibc compatibility and missing Vulkan ICD behavior remain unverified. |
| Windows build environment | `BLOCKED` | No Windows host/VM/CI runner available. |
| Windows runtime environment | `BLOCKED` | No Windows host available. |

### Minimal Reproducible Windows 11 Validation Checklist (For Future Run)

Do **not** substitute Wine or cross-compilation for native Windows runtime evidence; CI compilation alone counts as `BUILD` only.

1. **Prerequisites on Windows 11:**
   - Rust via `rustup` (`rust-toolchain.toml` selects `1.100.0` automatically) with `x86_64-pc-windows-msvc` target.
   - Visual Studio Build Tools 2022 (*Desktop development with C++* workload) + CMake on `PATH`.
   - DirectX 11+ capable GPU/driver.
2. **Commands (PowerShell / terminal):**
   ```powershell
   git checkout spike/gpui-native-window
   cd spikes/gpui-native-window
   cargo check
   cargo test
   cargo build --release
   .\target\release\pond-gpui-spike.exe
   ```
3. **Record:** Windows 11 build number, GPU/driver, clean/release compile times, release binary size, `[spike-metric] first_render_ms=...`, nav clicks (`Overview`/`Conversation`/`Settings`), counter (`-`/`+`/`Reset`), Settings error toggle, resize + min-size clamp (`640×420`), `Tab`/`Shift+Tab`/`Enter`/`Space`/`Ctrl+Q`, and optional Narrator check.

## 9. Distribution Assessment

`ldd target/release/pond-gpui-spike` reports 10 direct shared libs (`libxcb.so.1`, `libxcb-xkb.so.1`, `libXau.so.6`, `libXdmcp.so.6`, `libxkbcommon.so.0`, `libxkbcommon-x11.so.0`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `ld-linux-x86-64.so.2`). Vulkan and Wayland client libraries load dynamically at runtime.

- *Local execution:* **PASS** (`AUTO` + `MANUAL` on current Linux host).
- *Portable binary:* `38 MiB` unstripped release binary is plausible on comparable glibc/Wayland/X11/Vulkan Linux desktops (`UNTESTED` on a second distro).
- *Redistributable package:* Plausible via `.deb`/`.rpm`/AppImage/Flatpak (Linux) and MSI/NSIS/ZIP (Windows, once built).
- *Fully self-contained installation:* Still relies on OS Vulkan/GPU drivers (Linux) or DirectX 11+ (Windows).
- *Blockers:* Rolling-distro glibc linkage, untested clean-Linux install, untested Windows build/packaging.

## 10. Maintainability Assessment

Maintainable for a small Pond codebase **if** GPUI stays strictly inside the Presentation layer, `rust-toolchain.toml` + `Cargo.lock` are pinned tightly, pure-Rust Core/state stays decoupled, and third-party GPUI widget crates are avoided until justified. Expect noticeable CI build times without dependency caching.

## 11. Evidence References

- Spike A outputs: `rustc 1.99.1` `E0658` failure (`gpui-macros-0.3.0/src/derive_inspector_reflection.rs:169:29`), `cargo info gpui` (`0.3.0`, `rust-version: unknown`), upstream `rust-toolchain.toml` (`1.100.0`).
- Passing checks on `1.100.0`: `cargo fmt --check` (`0`), `cargo check` (`0`), `cargo clippy --all-targets -- -D warnings` (`0`), `cargo test` (`4 passed; 0 failed`).
- `AUTO` runtime: Wayland cold/warm (`1826 ms` / `94 ms`, `~79.0 MiB` RSS), X11 (`114 ms`, `~78.7 MiB` RSS), Hyprland client JSON (`xwayland: false`, `class: ""`, `title: "Pond — GPUI Spike"`, `first_render_ms=113`, `final_ticks=5`, exit `0`).
- `MANUAL` runtime: Run 1 `first_render_ms=99`, Run 2 `first_render_ms=83`, window open, normal interaction, resize + live viewport widget update, counter update, no visual/stability issues observed.
- Screenshots: None committed (one temporary capture during automated inspection captured the active workspace rather than the newly mapped workspace 2 window and was deleted immediately; do not claim visual pixel review from automation).
- Primary sources: [zed-industries/gpui](https://github.com/zed-industries/gpui), [gpui_platform README](https://github.com/zed-industries/gpui/blob/main/crates/gpui_platform/README.md), [GPUI Accessibility docs](https://github.com/zed-industries/gpui/blob/main/docs/src/app/accessibility.md).

## 12. Updated Decision Matrix

| Criterion | Assessment | Primary Evidence |
| --- | --- | --- |
| Native desktop experience | **Strong** — standalone Wayland/X11 window, `83–114 ms` warm first render, `~79 MiB` idle RSS, no browser. | `MANUAL`, `AUTO` |
| Linux feasibility | **GO (strong)** — builds and runs cleanly on Wayland/Hyprland and X11 with live resize/counter verified. | `MANUAL`, `AUTO`, `BUILD` |
| Windows feasibility | **BLOCKED** — no Windows host/VM/MSVC toolchain available; requires real Windows 11 run. | `BLOCKED`, `DOC` |
| Application state management | **Strong** — pure-Rust state decoupled cleanly from GPUI entities (`4/4` unit tests). | `MANUAL`, `AUTO`, `BUILD` |
| Component composition | **Good** — concise builder API and helpers; Rust 2024 requires `+ use<>` capture annotations. | `BUILD` |
| Performance potential | **Strong** — GPU-accelerated, non-blocking async executor, fast warm startup, moderate RSS. | `MANUAL`, `AUTO` |
| Developer ergonomics | **Mixed** — clean API and diagnostics, offset by pre-1.0 API churn, unset MSRV, and slow initial builds. | `BUILD`, `DOC` |
| Dependency complexity | **Heavy** — `442` active Linux crates (`645` locked), `5.6 GiB` `target/`, `38 MiB` unstripped release binary. | `BUILD` |
| Distribution feasibility | **Moderate** — small direct `ldd` list; relies on OS Vulkan/display drivers, clean-distro & Windows untested. | `BUILD`, `UNTESTED` |
| Long-term maintainability | **Moderate (with discipline)** — viable with pinned toolchain/lockfile and strict Presentation/Core boundary. | `BUILD`, `DOC` |
| Accessibility considerations | **Promising / BLOCKED at runtime** — `accesskit_unix` wired on Wayland & X11; host `IsEnabled=false` and no Orca. | `DOC`, `BUILD`, `BLOCKED` |

## 13. Updated Verdict & Recommendation

- **Linux:** **GO** *(for continuing architecture evaluation; run a quick check of the remaining `UNTESTED` controls/shortcuts when convenient and set `WindowOptions.app_id` in future real builds).*
- **Windows:** **BLOCKED** *(evidence gap — execute the checklist in Section 8 on a real Windows 11 host before finalizing `ADR-01`).*
- **Overall:** **CONDITIONAL GO** — GPUI `0.3.0` is sufficiently validated on Linux to serve as Pond's **leading UI framework candidate**, with no blocker observed in GPUI itself on Linux. Do not permanently lock `ADR-01` across platforms until Windows 11 native validation completes and host accessibility is verified.

*(If Windows validation later uncovers blocking issues, alternative native Rust UI frameworks such as `iced` or `slint` remain fallback candidates for a separate spike — do not start one automatically.)*
