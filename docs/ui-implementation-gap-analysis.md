# Pond — UI Design-to-Code Gap Analysis

**Status:** Audit & Planning Only — Documentation Specification (No Source Code Modified)

Compares Pond's documented target UI architecture ([ui-architecture.md](ui-architecture.md), `ADR-008`, `ADR-009`) against the current GPUI implementation on `main`. Preserves `ADR-001` through `ADR-007` and does not expand MVP scope or start Goose ACP integration.

> **Baseline notice:** Audited on branch `main` at commit `1f0db98557a465ce39992b4f31b656c9a96d5c53`. The working tree contains uncommitted documentation-only updates from the preceding UI-architecture pass plus the subsequent **UI Slice A** implementation in `crates/pond-desktop/` (`icons.rs`, `ui_state.rs`, `navigation.rs`, `main.rs`, `shell.rs`); `pond-core`, manifests, and `Cargo.lock` remain untouched.

---

## Executive Summary

- **Current desktop baseline (`crates/pond-desktop/`):** `1,484` lines across 9 files implementing the clean Slice 1.2 native GPUI foundation (`Theme::dark()` with 40 fields, 7 inline outline SVG icons, 10 public UI primitives, a flat two-panel sidebar shell, 3 views, and 2 automated WCAG AA contrast unit tests).
- **Available core foundation (`crates/pond-core/`):** `7,091` lines across 12 files (`71` unit tests) already implement Slices 2–4 (`PondConfig`, `ExecutionContext`, `Session`, `TranscriptRecord`, `AgentAdapter`, `MockAdapter`, and `SessionCoordinator`). **`pond-desktop` currently consumes only `AppState` and `Route`.**
- **Primary gaps vs. target architecture:**
  1. **No Layer 3 domain-contract `widgets/` directory** — execution context, agent status, and workspace metadata are rendered inline across three files.
  2. **No `UiShellState` for ephemeral UI state** — sidebar navigation is a flat `Route::ALL` loop with no independently collapsible groups and no contextual overlay/inspector host slot.
  3. **Incomplete decoupling from `PondShell`** — `overview.rs` and `conversation.rs` accept `&mut Context<PondShell>` directly, and `PondShell::handle_composer_key` lives on the shell rather than in a conversation-owned handler/module.
  4. **Missing tokens, icons, and global overlay keyboard mechanics** — semantic `success`/`warning`/`info`/`disabled`/`scrim` tokens, chevron/close/status icons, global `Escape` binding, and overlay focus trapping/restoration are absent.
  5. **Narrow desktop status contract** — `pond_core::AgentStatus` currently has only one variant (`Disconnected`).
- **Recommended first implementation slice:** **UI Slice A — Two-Panel Shell State & Collapsible Sidebar Groups** (`pond-desktop` only, zero `pond-core` changes, zero new dependencies, completely independent of Phase 04 Slice 5 `GooseAcpAdapter`).

---

## 1. Current Implementation Inventory

### 1.1 `crates/pond-desktop/src/` (`1,484` lines, 9 files)

| File | Lines | Key Symbols | Observed Responsibility |
| --- | --- | --- | --- |
| `main.rs` | 68 | `main`, `WINDOW_TITLE` | Creates GPUI app, binds 6 global keys (`tab`, `shift-tab`, `ctrl-1..3`, `ctrl-q`), configures `WindowOptions` (`app_id: Some(APP_ID)`), opens `PondShell`, focuses `root_focus`. **No global `Escape` binding.** |
| `theme.rs` | 225 | `APP_ID`, window/layout/font constants, `Theme` (40 fields), `Theme::dark()` | Single source of truth for graphite dark + muted violet palette, spacing (`space_1`..`space_8`), radii (`radius_sm`..`radius_full`), and 2 WCAG AA contrast unit tests. Missing reserved semantic tokens (`success`, `warning`, `info`, `disabled`), overlay scrim token, and monospace line-height constant. |
| `icons.rs` | 36 | `Icon` (7 variants), `render_icon` | Bundled `24×24` outline SVGs (`PondRipple`, `LayoutGrid`, `MessagesSquare`, `Settings`, `FolderOpen`, `ArrowUp`, `Trash`) rendered via GPUI `svg()`. Missing chevron (expand/collapse), close (`X`), and semantic status icons. |
| `components.rs` | 358 | `TooltipText` (private), `pond_mark_badge`, `surface_card`, `section_header`, `page_header`, `status_badge`, `info_row`, `primary_button`, `secondary_button`, `ghost_destructive_button`, `unavailable_send_button` | 10 public UI primitive functions. Note minor magic pixel literals (`6.0` status dot, `36.0`/`44.0` button heights, `10.0` send radius, `16.0` icon sizes), `border_2` vs `border_1` focus-border variation, and neutral-only `status_badge` (always uses `theme.text_muted` dot). |
| `shell.rs` | 352 | `actions!` (`FocusNext`, `FocusPrev`, `GoOverview`, `GoConversation`, `GoSettings`, `Quit`), `PondShell` (`state`, `theme`, `root_focus`, `composer_focus`), `navigate_to`, `handle_composer_key`, `route_icon`, `render_sidebar`, `render_content`, `Render` | Owns `AppState::default()`, `Theme::dark()`, and focus handles. Renders flat `Route::ALL` sidebar, static `EXECUTION MODE` footer, and `Role::Main` content region (`overflow_y_scroll` on `Overview`/`Settings`, `overflow_hidden` on `Conversation`). **No collapsible groups, no overlay/inspector host slot.** |
| `views/mod.rs` | 3 | `pub mod conversation, overview, settings` | Module declarations only. |
| `views/overview.rs` | 139 | `render_overview(state, theme, cx)` | Hero page header + `Current Workspace` card (folder icon box, neutral `status_badge`, inset monospace path box, `Execution` & `Agent state` `info_row`s, `Open conversation` / `Settings` buttons). **Accepts `&mut Context<PondShell>`** directly. |
| `views/conversation.rs` | 200 | `render_conversation(state, theme, composer_focus, window, cx)` | Page header, centered empty state (`pond_mark_badge` + static copy), and multiline composer (`Role::TextInput`, `Clear` ghost button, `unavailable_send_button`, status text). **Accepts `&mut Context<PondShell>`** and delegates keypresses back to `PondShell::handle_composer_key`. |
| `views/settings.rs` | 103 | `render_settings(state, theme)` | Already thin and `PondShell`-free. Four static `surface_card`s: `Application`, `Runtime & Execution`, `Appearance`, `Upcoming Configuration`. Note: `"Upcoming Configuration"` copy predates Slices 2–4 merging into `pond-core`. |

### 1.2 Relevant `crates/pond-core/src/` Boundaries (`7,091` lines, 12 files)

| File | Lines | Used by `pond-desktop`? | Relevance to UI Architecture |
| --- | --- | --- | --- |
| `route.rs` | 68 | **Yes** | `Route::{Overview, Conversation, Settings}`. Carries presentation-adjacent helpers (`id()`, `shortcut_hint()`). |
| `state.rs` | 483 | **Partial** | `AppState` is used via `AppState::default()`; `ExecutionContext`, `from_config()`, `from_load_outcome()`, `select_engine()`, and `set_configured_workspace_dir()` are **unused**. `AgentStatus` contains only `Disconnected`. |
| `config.rs`, `config_store.rs` | 596 / 418 | No | Non-secret TOML config (`EngineMode::Goose` default, `Mock` opt-in, `workspace_dir: Option<PathBuf>`). Ready for Slice 6 UI wiring. |
| `session_event.rs`, `session.rs` | 307 / 825 | No | Single-session lifecycle state machine, `PermissionPrompt`, `ToolActivityRecord`, `SessionFailure`, bounded streaming buffers. |
| `transcript.rs`, `transcript_store.rs` | 987 / 833 | No | Finalized user/assistant JSONL transcript persistence with integrity checks. |
| `adapter.rs`, `mock_adapter.rs`, `coordinator.rs` | 244 / 734 / 1,557 | No | `AgentAdapter`, `MockAdapter` (`MAX_MOCK_QUEUE_EVENTS = 512`), `SessionCoordinator` (`StepReport`, `StepStatus`, fault latch). |
| `lib.rs` | 39 | Yes | Re-exports public `pond-core` API. |

### 1.3 Verified Cross-Cutting Observations
- **Dialogs, overlays, and contextual UI:** Only GPUI `.tooltip(...)` (`TooltipText` in `components.rs`) exists. There is zero backdrop scrim, modal dialog, contextual overlay, or dismissible inspector layer.
- **Keyboard & accessibility:** `Tab`/`Shift+Tab`, `Ctrl+1..3`, `Ctrl+Q`, composer `Escape` (unfocuses back to `root_focus`), `Enter`/`Shift+Enter`, `Backspace`, `Role::{Main, Navigation, Heading, Button, Region, TextInput}`, `aria_label`, and `focus_visible` rings are implemented. Live AT-SPI2/Orca and Windows Narrator verification remain `BLOCKED`.
- **Dead code:** None identified inside `crates/pond-desktop/src/` (`PondShell` and all 10 primitives are actively called). Minor stale copy exists in `views/settings.rs` (`"Upcoming Configuration"` says non-secret local config files are scheduled for later slices despite Slice 2 being implemented in `pond-core`).

---

## 2. Five-Layer Architecture Gap Matrix

Classifications match target layers in [ui-architecture.md](ui-architecture.md): `IMPLEMENTED`, `PARTIALLY IMPLEMENTED`, `MISSING`, `NEEDS REFACTORING`, `NOT APPLICABLE YET`.

| Layer | Target Specification | Current Status | Evidence & Rationale |
| --- | --- | --- | --- |
| **1. Tokens and Assets** | `theme.rs`, `icons.rs`: 3-tier tokens, WCAG AA contrast tests, inline outline SVGs. | **`PARTIALLY IMPLEMENTED`** | `Theme::dark()` (40 fields) and 7 inline SVGs exist with passing contrast tests. Missing reserved semantic tokens (`success`, `warning`, `info`, `disabled`), overlay scrim token, chevron/close/status icons, and minor magic pixel constants in `components.rs`. |
| **2. Shared Primitives** | `components.rs` / `components/`: domain-agnostic controls including collapsible group header and overlay/dialog frame. | **`PARTIALLY IMPLEMENTED`** | 10 primitives exist (`surface_card`, `page_header`, `section_header`, `info_row`, `pond_mark_badge`, 3 buttons, `status_badge`, `unavailable_send_button`). Missing collapsible group header, overlay/dialog frame, reusable nav-item primitive, and toned `status_badge`. `components.rs` is already `358` lines (above the `100`-line review trigger in [engineering-rules.md](engineering-rules.md)). |
| **3. Domain-Contract Widgets** | `widgets/`: page-decoupled widgets driven by `pond-core` contracts and callbacks. | **`MISSING`** | No `widgets/` module exists. Execution context, agent status, workspace path, and composer widgets are rendered inline inside `shell.rs`, `overview.rs`, `conversation.rs`, and `settings.rs`. |
| **4. Shared Layouts and Application Shell** | `shell.rs` + layout helpers: two-panel frame, independently collapsible sidebar groups, scroll/content wrapper, overlay/inspector host slot, `Escape` handling. | **`PARTIALLY IMPLEMENTED` / `NEEDS REFACTORING`** | Two-panel `flex_row` frame (`SIDEBAR_WIDTH` + `Role::Main`) and `PondShell::navigate_to` exist. Lacks `UiShellState`, collapsible sidebar groups, shared centered page-container helper, overlay/inspector host slot (`relative()` root + absolute layer), and global `Escape` + focus-restoration stack. `PondShell` also holds `handle_composer_key` (`352` lines). |
| **5. Thin Page Composition Roots** | `views/{overview,conversation,settings}.rs`: thin views composing shared layouts and widgets with minimal page coupling. | **`PARTIALLY IMPLEMENTED`** *(future routes: **`NOT APPLICABLE YET`**)* | `views/settings.rs` is already thin and `PondShell`-free. `views/overview.rs` and `views/conversation.rs` depend on `&mut Context<PondShell>` directly. Future post-MVP views (e.g., `Command Center`) are `NOT APPLICABLE YET`. |

---

## 3. Reusability Audit

### 3.1 Already Suitable for Reuse (Keep As-Is)
- `Theme::dark()` and layout/font constants (`theme.rs`).
- `render_icon` and `Icon` enum (`icons.rs`).
- `surface_card`, `page_header`, `section_header`, `info_row`, `pond_mark_badge` (`components.rs`).
- `primary_button`, `secondary_button`, `ghost_destructive_button` (`components.rs`).

### 3.2 Reusable Patterns Currently Coupled to Specific Files
- **Sidebar nav item (`shell.rs`, lines 107–184):** Inline inside `PondShell::render_sidebar`; extract to `components` when adding collapsible group headers so both share focus/hover/active styling.
- **Sidebar execution-mode footer (`shell.rs`, lines 234–262):** Hardcodes `"EXECUTION MODE"` + `"No sandbox · {agent_label}"` directly inside `shell.rs` rather than consuming a shared `ExecutionContext` widget.
- **Workspace path code box (`overview.rs`, lines 77–91):** Styled inset monospace path box reusable anywhere a filesystem path is highlighted.
- **Composer input & key handling (`shell.rs` lines 49–85 + `conversation.rs` lines 135–196):** Split across two files and bound to `PondShell` instead of a cohesive composer module/widget.
- **`unavailable_send_button` (`components.rs`, lines 318–357):** Named and styled strictly for the disconnected Slice 1.2 state; will need an explicit enabled/unavailable contract when Slice 6 connects a session.

### 3.3 Duplicated UI Behavior
- **Execution / agent / workspace status:** Rendered independently in three places (`shell.rs` sidebar footer, `overview.rs` workspace card, `settings.rs` `Runtime & Execution` card).
- **Centered page wrapper:** Repeated identically in `overview.rs`, `conversation.rs`, and `settings.rs` (`w_full().max_w(px(...)).mx_auto().flex().flex_col().gap(...)`).
- **Vertical `info_row` stacks:** Repeated in `overview.rs` and `settings.rs` (`div().flex().flex_col().gap(px(theme.space_3))`).
- **Interactive state styling:** Hover/pressed/`focus_visible` boilerplate repeated manually across `primary_button`, `secondary_button`, `ghost_destructive_button`, `unavailable_send_button`, and the inline sidebar nav item.

### 3.4 Practical Extraction Filter (Avoid Premature Abstraction)

| Candidate | Decision | Justification |
| --- | --- | --- |
| `ExecutionContextBar` (reads `&ExecutionContext`) | **Extract (UI Slice B)** | Clear `pond-core` contract; removes duplicated status framing across `shell.rs`, `overview.rs`, and `settings.rs`; enforces `ADR-004`/`ADR-007` honesty. |
| Toned `status_badge` / `EngineStatusIndicator` | **Extract (UI Slice B)** | Directly needed for `Disconnected`, `Mock`, `Ready`, `NotConfigured`, and `Error` across sidebar, `Overview`, and `Settings`. |
| `ActionableErrorBanner` | **Extract (UI Slice D)** | Reused for `NotFound`, `NotConfigured`, `ProcessExited`, and `PermissionDenied` (`minimal-prototype-spec.md` §4). |
| `PermissionPromptDialog` (reads `&PermissionPrompt` + callbacks) | **Extract (UI Slice D)** | Clear security/consent contract (`ADR-007`); must remain page-decoupled and rendered inside the contextual overlay host. |
| `ToolActivityList` (reads `&[ToolActivityRecord]`) | **Extract (UI Slice D)** | Clear `pond-core` contract; reusable in `Conversation` and optional inspector overlay. |
| `conversation.rs` empty state | **Keep local** | Single use case today; extract only if a second destination shares the exact pattern. |
| `settings.rs` static cards (`Application`, `Appearance`) | **Keep local** | Already concise and thin; no second use case. |
| Generic widget registry / trait framework | **Do NOT build** | Violates `ADR-009` practical reuse threshold and adds zero MVP value. |

### 3.5 Missing Widget Contracts & State Ownership Gaps
- `AppState::execution_context()` exists in `pond-core` (`state.rs:206`) but is never called by `pond-desktop`.
- `pond_core::AgentStatus` only has `Disconnected`; it cannot yet represent `MockReady`, `Starting`, `Streaming`, `AwaitingPermission`, `NotFound`, `NotConfigured`, or `Error`.
- No `UiShellState` struct exists in `pond-desktop` to separate ephemeral UI state (group collapse flags, open overlay/inspector target) from `pond_core::AppState`.
- `pond_core::Route` currently carries UI-specific `id()` and `shortcut_hint()` strings; acceptable for MVP scale, worth keeping in mind if routes grow.

---

## 4. Navigation and Layout Gap Analysis

| Requirement (`ADR-008` / [ui-architecture.md](ui-architecture.md)) | Current State | Gap & Adaptation Type |
| --- | --- | --- |
| **Independently collapsible sidebar groups** | Flat `Route::ALL` loop in `shell.rs:107`. | **Missing — Incremental + `UiShellState`:** Add `NavGroup` enum, `BTreeSet<NavGroup>` or bool flags in `UiShellState`, chevron icons, and reusable disclosure header primitive. |
| **Workspace, Command Center, Resources, and System groups** | Only 3 routes exist: `Overview`, `Conversation`, `Settings`. | **Scope-sensitive — Do NOT stub unbuilt routes:** Map approved MVP routes to **`Workspace`** (`Overview`, `Conversation`) and **`System`** (`Settings`). Defer **`Resources`** until Phase 04 Slice 7 introduces real tool/MCP discovery. Defer **`Command Center`** beyond MVP (per [project-brief.md](project-brief.md) §4). Never render empty placeholder groups or fake destinations ([engineering-rules.md](engineering-rules.md) §3). |
| **Adaptive main content panel** | `PondShell::render_content` (`shell.rs:265`) switches views inside `Role::Main` with `overflow_y_scroll` hardcoded per route. | **Partial — Incremental:** Extract shared page container helper (`CONTENT_MAX_WIDTH` / `COMPOSER_MAX_WIDTH`) while keeping scroll mode configurable per destination. |
| **Active-route preservation** | Switching routes preserves `conversation_draft` in `AppState` and refocuses `root_focus`. | **Partial — Verify on group collapse:** Collapsing the group containing `active_route` must hide its links visually without changing `state.active_route()` or clearing drafts. |
| **Contextual overlays and dialogs** | Only `.tooltip(...)` exists; no backdrop or modal host. | **Missing — Architectural:** Convert root container in `PondShell::render` to a `relative()` host with an optional absolute scrim/overlay slot, blocking/dismissible semantics, and focus trap/restoration. |
| **Optional inspectors without permanent third panel** | Absent. | **Missing — Architectural (Slice 7):** Implement only as a transient dismissible overlay/drawer reusing shared metadata widgets; never add a permanent third column. |
| **Keyboard navigation & accessibility** | `Tab`/`Shift+Tab`, `Ctrl+1..3`, `Ctrl+Q`, composer `Escape` work; `Role` + `aria_label` set on current controls. | **Partial — Incremental + Blocked Gate:** Add global `Escape` action, `Enter`/`Space`/`ArrowLeft`/`ArrowRight` group-disclosure keys, and AccessKit expanded state metadata once GPUI `0.3.0` API support is verified. Live AT-SPI2/Orca and Windows Narrator remain `BLOCKED`. |

**Summary distinction:**
- *Incremental adaptations:* group definitions for active routes, chevron/close icons, semantic tokens, shared page container helper, `ExecutionContextBar`.
- *Architectural changes:* `UiShellState` ownership, contextual overlay/inspector host with focus-restoration stack, decoupling views from `&mut Context<PondShell>`, and expanding `pond_core::AgentStatus` when Slice 6 wires `SessionCoordinator`.

---

## 5. Implementation Risk Assessment

| Area | Severity | Concrete Risk & Mitigation |
| --- | --- | --- |
| **Existing GPUI state management** | `MEDIUM` | Mixing ephemeral UI state (`collapsed_groups`, `active_overlay`) into `pond_core::AppState` would break core purity (`ADR-003`). **Mitigation:** Keep all UI-only state inside `UiShellState` in `pond-desktop`. |
| **Route transitions & active-route preservation** | `MEDIUM` | Collapsing a group containing the active route could accidentally reset navigation or leave a focused sidebar link unmounted without refocusing `root_focus`. **Mitigation:** Refocus `root_focus` if the collapsed group held the focused item; never mutate `state.active_route()`. |
| **Component ownership & `Context<PondShell>` lifetimes** | `HIGH` | `overview.rs` and `conversation.rs` take `&mut Context<PondShell>`, risking borrow-checker friction and circular module dependencies when extracting reusable widgets. **Mitigation:** Pass read-only state snapshots + explicit callback closures or small action types (`OnClick` / `cx.listener` constructed at the view composition root). |
| **Keyboard focus & overlay focus restoration** | `HIGH` | Unmounting a focused control or opening/closing a dialog can strand GPUI focus and silently break `Ctrl+1..3` / `Ctrl+Q` / `Escape` shortcuts (previously observed during Slice 1 hardening). **Mitigation:** Save invoking `FocusHandle` before opening overlays, trap `Tab` within blocking dialogs, and explicitly restore focus on close or fallback to `root_focus`. |
| **Accessibility (`AT-SPI2` / `Orca` / `Narrator`)** | `HIGH` | Disclosure expanded state, dialog focus trapping, and modal announcements cannot be live-verified on the current Linux host (host a11y disabled, `orca` absent). **Mitigation:** Populate documented GPUI `Role`/`aria_label` APIs and keep live screen-reader status honestly marked `BLOCKED`. |
| **Existing automated tests (`71` core + `2` desktop)** | `LOW` | Contrast tests in `theme.rs` only validate hex constants; `pond-core` tests are unaffected by desktop-only refactors. **Mitigation:** Add contrast assertions for every new semantic/scrim token and pure unit tests for `UiShellState` transitions. |
| **Future Goose ACP integration coupling** | `MEDIUM` | Designing widgets around Goose-specific strings or async ACP streams would violate `ADR-002`. **Mitigation:** Bind widgets exclusively to existing `pond-core` contracts (`ExecutionContext`, `PermissionPrompt`, `ToolActivityRecord`, `AdapterError`). Keep Slice 5 independent. |
| **Reusable widget contract churn** | `MEDIUM` | Over-extracting speculative widgets before Slice 6 session wiring creates throwaway API churn. **Mitigation:** Extract only widgets backed by concrete current reuse or settled `pond-core` contracts. |

---

## 6. Prioritized Incremental Implementation Roadmap

All UI slices keep `Cargo.lock` unchanged (zero new dependencies) and leave Phase 04 Slice 5 (`GooseAcpAdapter` in `pond-core`) completely unblocked and separate.

### UI Slice A — Two-Panel Shell State & Collapsible Sidebar Groups *(Implemented in Working Tree)*
- **Implementation status:** Completed on top of `1f0db98557a465ce39992b4f31b656c9a96d5c53` (`crates/pond-desktop/src/{icons.rs,ui_state.rs,navigation.rs,main.rs,shell.rs}`). Added `Icon::ChevronDown`/`ChevronRight`, pure-Rust `NavGroupId`/`UiShellState` with `4` unit tests, decoupled `nav_item`/`nav_group` disclosure primitives (`Role::Button`, `aria_expanded`, `aria_selected`, `aria_keyshortcuts`, `Role::Group`, `"left"`/`"right"` keys), and collapsed active-route indicator. Live Hyprland `0.57.2` keyboard (`Tab`/`Shift+Tab`/`Return`/`Space`/`Left`/`Right`/`Escape`/`Ctrl+1..3`/`Ctrl+Q`) and resize (`1040×680`, `720×480`) interactions passed via screenshot inspection. Pointer-click injection and live AT-SPI2/Orca verification remain `BLOCKED` on this host. UI Slices B–E are not started.
- **Objective:** Introduce `UiShellState` and independently collapsible sidebar groups organizing only approved active MVP routes (`Workspace`: `Overview`, `Conversation`; `System`: `Settings`).
- **Files likely modified:** `crates/pond-desktop/src/icons.rs`, `crates/pond-desktop/src/components.rs`, `crates/pond-desktop/src/shell.rs`, optional new `crates/pond-desktop/src/ui_state.rs`.
- **Dependencies:** None (pure `pond-desktop` change on current `main`).
- **Reusable components/widgets:** New `chevron_right`/`chevron_down` icons, `nav_group_header` disclosure primitive, extracted `nav_item` primitive (shared hover/pressed/focus styling).
- **Expected behavior:** Each sidebar group toggles independently via mouse click, `Enter`/`Space`, and `ArrowLeft`/`ArrowRight`; collapsing a group containing the active route keeps that route and any draft intact; if focus was inside the collapsed group, focus safely returns to the group header or `root_focus`.
- **Acceptance criteria:** Zero changes to `pond-core`; zero new crates; zero placeholder empty groups; active route and draft survive collapse/expand cycles; Wayland release launch verified manually.
- **Tests required:** Pure-Rust unit tests for `UiShellState` (independent toggle, collapse-active-route preservation, default expanded state); `cargo test --workspace`; `cargo clippy --workspace --all-targets -- -D warnings`.
- **Regression risks:** `MEDIUM` (keyboard focus loss when hiding a focused nav item; shortcut breakage if `root_focus` is not restored).

### UI Slice B — Shared Layout Helpers, Semantic Tokens & Core-Contract Status Widgets
- **Objective:** Eliminate duplicated status rendering and repeated page-container boilerplate by adding semantic/scrim tokens and extracting `ExecutionContextBar` and toned `status_badge`.
- **Files likely modified:** `crates/pond-desktop/src/theme.rs`, `crates/pond-desktop/src/components.rs`, new `crates/pond-desktop/src/widgets/mod.rs` & `widgets/execution_context.rs`, `crates/pond-desktop/src/shell.rs`, `crates/pond-desktop/src/views/overview.rs`, `crates/pond-desktop/src/views/settings.rs`.
- **Dependencies:** UI Slice A.
- **Reusable components/widgets:** `ExecutionContextBar` (reads `&pond_core::ExecutionContext`), toned `status_badge` (neutral/`info`/`success`/`warning`/`error`), shared `page_container` layout helper, decoupled `overview.rs` callback signature.
- **Expected behavior:** `shell.rs`, `overview.rs`, and `settings.rs` display consistent execution context (**"Host Environment — No Sandbox"**) and agent status sourced from `state.execution_context()`. Stale `settings.rs` copy updated to match Slice 2–4 core status honestly.
- **Acceptance criteria:** Zero inline ad-hoc hex colors; all new color/semantic tokens pass WCAG AA contrast unit tests; `ExecutionContextBar` compiles with zero dependency on any specific view or `PondShell`.
- **Tests required:** Expanded `theme.rs` contrast unit tests for all new tokens; `cargo test --workspace`; visual Wayland screenshot check at default (`1040×680`) and minimum (`720×480`) sizes.
- **Regression risks:** `LOW–MEDIUM` (sidebar footer height/wrapping at minimum window height; long workspace path overflow).

### UI Slice C — Contextual Overlay Host & Focus Restoration
- **Objective:** Add the single reusable contextual overlay/dialog host slot to the two-panel shell with global `Escape` handling and focus restoration (no permanent third panel).
- **Files likely modified:** `crates/pond-desktop/src/main.rs`, `crates/pond-desktop/src/theme.rs` (scrim token), `crates/pond-desktop/src/icons.rs` (`Close` icon), `crates/pond-desktop/src/components.rs` (`overlay_dialog_frame`), `crates/pond-desktop/src/ui_state.rs`, `crates/pond-desktop/src/shell.rs`.
- **Dependencies:** UI Slices A and B.
- **Reusable components/widgets:** `overlay_dialog_frame`, `ActiveOverlay` enum in `UiShellState`, saved `return_focus: Option<FocusHandle>`.
- **Expected behavior:** Opening an overlay renders a scrim + elevated dialog over the two-panel layout without altering sidebar or main panel width. Pressing `Escape` dismisses non-blocking overlays and restores focus to the invoking trigger (falling back to `root_focus`). Blocking dialogs ignore backdrop click/`Escape` unless explicitly marked dismissible.
- **Acceptance criteria:** Fits cleanly at `720×480`; zero layout shift when opening/closing; zero third column introduced; focus never becomes stranded after close.
- **Tests required:** Pure-Rust `UiShellState` overlay open/dismiss/blocking unit tests; manual Wayland keyboard test (`Tab`, `Shift+Tab`, `Escape`, `Ctrl+Q`).
- **Regression risks:** `HIGH` (GPUI focus trapping and restoration across mounted/unmounted overlay trees; `Escape` interaction conflict with composer blur).

### UI Slice D — Live Session, Permission Dialog & Error Banner Wiring *(aligns with Phase 04 Slice 6)*
- **Objective:** Wire `pond-core`'s existing `PondConfig`, `SessionCoordinator` (with explicit `MockAdapter` opt-in; zero silent fallback from `Goose`), `transcript_store`, and blocking `PermissionPromptDialog` into `pond-desktop`.
- **Files likely modified:** `crates/pond-core/src/state.rs` (expand `AgentStatus` variants), `crates/pond-desktop/src/widgets/{permission_dialog,tool_activity,error_banner}.rs`, `crates/pond-desktop/src/views/conversation.rs`, `crates/pond-desktop/src/shell.rs`.
- **Dependencies:** UI Slices A–C (and **can integrate `MockAdapter` immediately without waiting for Slice 5 `GooseAcpAdapter`**).
- **Reusable components/widgets:** `PermissionPromptDialog` (`&PermissionPrompt` + `on_approve`/`on_deny`), `ToolActivityList` (`&[ToolActivityRecord]`), `ActionableErrorBanner`, updated composer widget (`enabled` vs `unavailable` send state).
- **Expected behavior:** Covers every state in [minimal-prototype-spec.md](minimal-prototype-spec.md) §4: explicit **Mock Engine (Offline Synthetic)** label, streaming chunks/thoughts, compact tool activity, blocking `Approve`/`Deny` dialog with host-environment notice, cooperative `Cancel`, and honest `NotFound`/`NotConfigured`/`ProcessExited` banners.
- **Acceptance criteria:** Zero silent fallback from `Goose` to `Mock`; zero Goose/ACP types imported in `pond-desktop`; manual walkthrough covers streaming, permission approve/deny, cancellation, and error banners cleanly.
- **Tests required:** `pond-core` unit tests for expanded `AgentStatus` mapping; full workspace verification + manual Linux Wayland walkthrough.
- **Regression risks:** `HIGH` (composer lifecycle/focus bugs, blocking vs non-blocking overlay rules, ensuring `Mock` output is never confused with a live agent).

### UI Slice E — External Tool Discovery Widgets & Optional Dismissible Inspector *(aligns with Phase 04 Slice 7)*
- **Objective:** Present read-only external tool / MCP metadata inside `Overview` and `Settings`, adding the `Resources` sidebar group **only** once real destinations exist, plus an optional dismissible inspector overlay/drawer for extended detail.
- **Files likely modified:** `crates/pond-core/src/` (tool registry per Slice 7), `crates/pond-desktop/src/widgets/tool_registry.rs`, `crates/pond-desktop/src/views/{overview,settings}.rs`, `crates/pond-desktop/src/shell.rs` (optional inspector overlay host).
- **Dependencies:** UI Slices A–D + Phase 04 Slice 7 core tool registry.
- **Reusable components/widgets:** Shared tool status/metadata widget reused across `Overview`, `Settings`, and optional dismissible inspector overlay (reuses UI Slice C host).
- **Expected behavior:** Shows missing/available/misconfigured tool status with manual setup guidance; approved-only MCP pass-through; **zero** permanent third panel, **zero** silent installs, **zero** default unrestricted shell runner.
- **Acceptance criteria:** Inspector opens/dismisses cleanly via `Escape` and restores focus; fits `720×480` without clipping.
- **Tests required:** Core tool-discovery unit tests + manual Wayland smoke walkthrough.
- **Regression risks:** `MEDIUM` (inspector vs dialog overlay stacking precedence; sidebar group growth at minimum window height).

---

## 7. Explicit Non-Goals (Do NOT Implement Yet)

- **Goose ACP subprocess integration / Tokio runtime** in UI slices (remains strictly in Phase 04 Slice 5 inside `pond-core`).
- **Placeholder `Command Center` or empty `Resources` sidebar groups/routes** (no dead stub pages).
- **Permanent third panel** or fixed right-hand inspector column (`ADR-008`).
- **Generic widget registry, plugin loader, or speculative trait hierarchies** (`ADR-009`).
- **Full rich-text composer editor** (cursor navigation, text selection, clipboard, IME — separate future slice).
- **Light theme or runtime theme switcher.**
- **Lua scripting or dynamic Lua UI widgets** (`ADR-006`).
- **Docker, sandbox, or container lifecycle UI** (`ADR-004`).
- **Background daemon, database, Telegram channel, scheduler, or multi-agent orchestration** (`ADR-003`, [project-brief.md](project-brief.md) §4).

---

## 8. Recommended First Implementation Slice

**Start with UI Slice A — Two-Panel Shell State & Collapsible Sidebar Groups.**

1. **Smallest safe blast radius:** Strictly confined to `crates/pond-desktop/` with zero edits to `pond-core`, zero new dependencies, and zero overlap with Phase 04 Slice 5 (`GooseAcpAdapter`).
2. **Establishes the architectural foundation first:** Introduces `UiShellState` and the reusable disclosure/nav-item primitives that Slices B–E depend on, while verifying active-route and draft preservation early.
3. **Independently verifiable:** Can be proven with pure-Rust `UiShellState` unit tests, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and a focused manual Wayland smoke check before touching tokens, overlays, or session wiring.
