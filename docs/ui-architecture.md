# Pond — UI & Widget Architecture

**Status:** Confirmed UI/UX Architecture Direction (`ADR-008`, `ADR-009`) — Documentation Specification Only

Defines Pond's Linear-inspired two-panel navigation architecture, reusable component and widget layering, composition guidelines, design-system ownership, and suggested incremental implementation sequence. Visual tokens and bundled icons remain specified in [design-system.md](design-system.md).

> **Implementation status:** In `crates/pond-desktop/`, Slice 1.2 provides the graphite dark + muted violet theme and inline outline SVG icons, **UI Slice A** implements `UiShellState` (`ui_state.rs`), independently collapsible `Workspace` (`Overview`, `Conversation`) and `System` (`Settings`) sidebar groups, and decoupled `nav_item` / `nav_group` primitives (`navigation.rs`), and the mock chat slice adds `widgets/message_list.rs` (`message_list`) while wiring `Conversation` to `pond_core::ChatController` + `MockAdapter` (offline simulated replies). Contextual overlays/dialogs, optional dismissible inspectors, and Goose ACP remain **confirmed architectural direction**, not yet implemented.

---

## 1. Preserved Architectural Constraints & Scope Boundaries

These decisions complement [architecture-decisions.md](architecture-decisions.md) (`ADR-001`–`ADR-007`) and do **not** authorize:

- Replacing GPUI (`gpui 0.3.0`, `ADR-001`).
- Introducing a web-based frontend, WebView shell, or local web server (`ADR-001`, `ADR-003`).
- Implementing Lua scripting or a Lua-driven UI layer prematurely (`ADR-006`).
- Adding unnecessary crates or dependencies beyond justified requirements.
- Modifying the engine-independent `pond-core` architecture (`ADR-002`, `ADR-003`).
- Starting Goose ACP subprocess integration or changing MVP execution boundaries (`ADR-002`, `ADR-004`, `ADR-005`).
- Introducing unapproved MVP destinations or features outside [project-brief.md](project-brief.md) and [minimal-prototype-spec.md](minimal-prototype-spec.md).

Pond retains its original identity (calm, minimal, precise graphite dark + muted violet aesthetic with the ripple mark) and host-environment transparency (explicit **"Host Environment — No Sandbox"** framing, `ADR-004`, `ADR-007`).

---

## 2. Two-Panel Navigation Architecture & Interaction Rules (`ADR-008`)

Pond uses a Linear-inspired **two-panel interface**:

1. **Left Navigation Sidebar:** Bounded vertical rail (`240 px` default in Slice 1.2) containing independently collapsible navigation groups and primary destination links.
2. **Main Content Panel:** Adaptive primary workspace that renders the active destination using shared page layout containers.

### Non-Negotiable Layout Rules

- **No permanent third panel.** Do not add a fixed right-hand inspector column or split-pane chrome that permanently competes for horizontal width.
- **Contextual overlays, dialogs, and optional inspectors only.** When secondary detail is required — such as blocking `Approve`/`Deny` permission prompts, tool-call input inspection, error details, or configuration help — present it as a contextual overlay, dialog, or transient dismissible inspector drawer that closes back to the two-panel workspace.

### Collapsible Navigation Groups

- **Independent state:** Each sidebar group expands and collapses independently (collapsing one group never affects another).
- **UI-only state ownership:** Group expansion flags live in `pond-desktop` ephemeral/UI-preference state, never in `pond-core` domain state (`PondConfig`, `AppState`, or `Session`).
- **Active destination preservation:** Collapsing a group that contains the currently active route hides its child links visually without navigating away, clearing conversation drafts, or resetting session view state.
- **Approved destinations only:** Initial groups organize existing/approved MVP destinations (`Overview`, `Conversation`, `Settings`) — do not invent unbuilt routes or placeholder sections just to populate groups.
- **Keyboard & accessibility rules:**
  - Group headers participate in logical `Tab` / `Shift+Tab` traversal.
  - `Enter` or `Space` toggles group expansion; `ArrowRight` expands and `ArrowLeft` collapses when focused on a group header (consistent with native disclosure patterns).
  - Visible `2 px` focus rings (`FOCUS_RING` / `FOCUS_RING_ON_ACCENT`) without layout shift.
  - Expose appropriate AccessKit disclosure role, label, and expanded state metadata once verified against live screen readers (currently `BLOCKED` on host AT-SPI2/Orca).

### Adaptive Main Content Panel & Overlays

- **Single adaptive surface:** Switching routes swaps the main panel view while preserving cross-route drafts and active session state in `pond-core` / shell state.
- **Overlay / dialog rules:**
  - Blocking dialogs (e.g., `PermissionPromptDialog`) require an explicit user action (`Approve` / `Deny`) and clearly show tool name, origin, raw inputs, `cwd`, and host-environment notice. No auto-approve default.
  - Non-blocking overlays and optional dismissible inspectors support `Escape` dismissal, backdrop click dismissal where safe, and return keyboard focus to the invoking trigger on close.
  - Elevate overlays with centralized surface, border, and scrim tokens from `theme.rs` — never ad-hoc inline colors.
- **Responsive desktop behavior:** Down to the minimum supported window size, content remains readable with wrapping/scrolling and zero horizontal clipping; overlays fit within viewport bounds without falling back to a third column.

---

## 3. Reusable Component & Widget Architecture (`ADR-009`)

UI code inside `crates/pond-desktop/` follows five unidirectional layers keeping domain logic, reusable presentation, and page composition distinct:

```mermaid
flowchart TD
    Core["pond-core (Domain State, Contracts, Adapter Boundary)"]
    Tokens["1. Design Tokens & Assets (theme.rs, icons.rs)"]
    Primitives["2. Shared UI Primitives (components.rs / components/)"]
    Widgets["3. Reusable Composable Widgets (widgets/ when extracted)"]
    Shell["4. Shared Page Layouts & Shell (shell.rs, layouts)"]
    Views["5. Page Composition Roots (views/{overview,conversation,settings}.rs)"]

    Tokens --> Primitives
    Primitives --> Widgets
    Widgets --> Shell
    Core -.->|"Read-only snapshots & typed actions"| Widgets
    Shell --> Views
    Widgets --> Views
    Core -.->|"AppState & Session snapshots"| Views
```

| Layer | Location (`crates/pond-desktop/src/`) | Responsibility | Must NOT Contain |
| --- | --- | --- | --- |
| **1. Design Tokens & Assets** | `theme.rs`, `icons.rs` | 3-tier tokens (`primitive → semantic → component`), WCAG AA contrast tests, bundled inline `24×24` outline SVGs. | Domain types, layout logic, runtime network fetches. |
| **2. Shared UI Primitives** | `components.rs` *(split into `components/` only when cohesive submodules are warranted)* | Domain-agnostic controls: primary/secondary/ghost buttons, focus-ring container, collapsible group header, nav item, status badge, `surface_card`, `info_row`, overlay/dialog frame, empty-state frame. | `pond-core` business rules, page-specific state structs, hardcoded hex colors. |
| **3. Reusable Composable Widgets** | `widgets/` *(created incrementally; currently `message_list.rs`)* | Domain-contract-driven widgets reusable anywhere their data contract fits (`message_list` implemented; future `ExecutionContextBar`, `EngineStatusIndicator`, `ToolActivityList`, `PermissionPromptDialog`, `ActionableErrorBanner`). | References to a specific host page, `AppShell` ownership, duplicate lifecycle logic, filesystem/engine I/O. |
| **4. Shared Page Layouts & Shell** | `shell.rs` *(and layout helpers when extracted)* | Two-panel frame, bounded sidebar with collapsible groups, standard page header/scroll container, contextual overlay/inspector host slot, global keyboard shortcuts (`Ctrl+Q`, `Escape`). | Duplicated view bodies, domain orchestration, business validation. |
| **5. Page Composition Roots** | `views/{overview,conversation,settings}.rs` | Thin page-level compositions binding `pond-core` snapshots and action callbacks into shared layouts and widgets. | Reimplemented buttons/badges/cards, ad-hoc colors, core state mutation rules. |

### State & Data Contract Separation

- **`pond-core` owns domain contracts:** `AppState`, `PondConfig`, `ExecutionContext`, `Session`, `TranscriptRecord`, `ToolActivityRecord`, `PermissionPrompt`, `AdapterError`, `SessionError`.
- **`pond-desktop` owns ephemeral UI state:** sidebar group expansion flags, active hover/focus/pressed states, composer viewport state, active contextual overlay or optional inspector target.
- **No duplicate source of truth:** UI widgets render derived snapshots from `pond-core` and emit explicit typed actions; they never cache independent copies of engine status, config, or session transcripts.

---

## 4. Widget Composition & Practical Reuse Guidelines

- **Decouple from the originating page:** A widget must depend only on its explicit data contract (e.g., `&ExecutionContext`, `&ToolActivityRecord`, `&PermissionPrompt`, or a small read-only view struct) plus action callbacks — never on `OverviewView`, `ConversationView`, `SettingsView`, or `AppShell`.
- **Compose small primitives:** Build widgets by composing shared buttons, badges, cards, rows, and disclosure headers rather than building monolithic multi-mode widgets driven by boolean flag matrices.
- **Single canonical implementation:** Equivalent UI behaviors (buttons, focus rings, collapsible group headers, status badges, overlay frames, error banners) have one shared implementation.
- **Practical reuse threshold (avoid speculative abstraction):**
  - Extract a shared **primitive** when two or more views/widgets need the same interaction or visual pattern.
  - Extract a reusable **widget** when it is reused across multiple destinations *or* owns a clear domain-contract boundary (such as `ExecutionContextBar` or `PermissionPromptDialog`).
  - Keep single-use layout glue local to its view until a real second use case appears.
  - Do **not** introduce generic widget registries, dynamic reflection layers, plugin frameworks, or unnecessary trait hierarchies.
- **Explicit state coverage:** Every reusable widget handles its applicable states cleanly without silent fallbacks: empty (first use / no data), loading / starting, populated, unavailable / not configured, recoverable error, and terminal failure (aligned with [engineering-rules.md](engineering-rules.md)).
- **Accessibility & keyboard parity:** Reusable interactive primitives and widgets encapsulate focus rings, disabled/unavailable affordances, keyboard activation (`Enter`/`Space`), and AccessKit metadata once so every call site inherits consistent behavior.

---

## 5. Design-System Ownership & Governance

| Artifact | Owns | Verification |
| --- | --- | --- |
| `crates/pond-desktop/src/theme.rs` | Single executable source of truth for colors, spacing, radii, typography, and border tokens. | Automated WCAG AA contrast unit tests (`cargo test -p pond-desktop`). |
| `crates/pond-desktop/src/icons.rs` | Bundled static `24×24` outline SVG icon assets rendered via GPUI `svg()`. | Visual review + zero external icon crates or runtime fetches. |
| [design-system.md](design-system.md) | Visual token tables, typography/spacing scales, icon inventory, and Slice 1.2 component baseline. | Kept synchronized when tokens or bundled icons change. |
| [ui-architecture.md](ui-architecture.md) | Two-panel navigation rules, collapsible group behavior, contextual overlays/inspectors, component/widget layering, and reuse rules. | Cross-checked against ADRs and implementation slices during review. |

- **No ad-hoc visual literals:** Views and widgets reference `theme.rs` tokens instead of inline hex colors, arbitrary spacing, or inconsistent corner radii.
- **Contrast invariant:** Any token change must preserve WCAG AA contrast (`>= 4.5:1` body text, `>= 3.0:1` UI boundaries and focus indicators) and pass `pond-desktop` unit tests.
- **No unmotivated visual churn:** Preserve Pond's calm graphite dark + muted violet identity and ripple mark across overlays, drawers, and new widgets.

---

## 6. Suggested Implementation Sequence (Non-Blocking to Slice 5)

This sequence guides future desktop work without blocking Slice 5 (`GooseAcpAdapter` in `pond-core`) and introduces **zero** new dependencies:

1. **UI Step 1 — Two-Panel Collapsible Sidebar Shell:** Add `pond-desktop` UI-only state for independently collapsible navigation groups and a reusable collapsible group header primitive organizing existing routes (`Overview`, `Conversation`, `Settings`). Confirm active-route and draft preservation when collapsing groups.
2. **UI Step 2 — Shared Page Layout & Core-Contract Widgets:** Extract shared page container/layout helpers and page-decoupled widgets backed by existing `pond-core` contracts (`ExecutionContextBar` showing active engine + **"Host Environment — No Sandbox"** notice, `EngineStatusIndicator`, and reusable `ActionableErrorBanner`). Reuse across `Overview`, `Conversation`, and `Settings`.
3. **UI Step 3 — Contextual Overlay Host & Live Session Widgets (aligns with Phase 04 Slice 6):** Add the reusable overlay/dialog host slot to the two-panel shell (`Escape` dismissal where safe, focus restoration), blocking `PermissionPromptDialog`, and reusable streaming/tool-activity widgets (`ToolActivityList`). No permanent third panel.
4. **UI Step 4 — Optional Dismissible Inspector & Tool Discovery Reuse (aligns with Phase 04 Slice 7):** Introduce a transient, dismissible inspector overlay/drawer only where extended tool/error/MCP detail warrants it, reusing shared metadata/status widgets across `Overview` and `Settings`.
