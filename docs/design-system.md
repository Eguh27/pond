# Pond — Visual Design System

**Status:** Phase 04 Slice 1.2 — Native Desktop Visual Foundation

Single source of truth for Pond's GPUI design tokens lives in [crates/pond-desktop/src/theme.rs](../crates/pond-desktop/src/theme.rs) and bundled outline SVG icons live in [crates/pond-desktop/src/icons.rs](../crates/pond-desktop/src/icons.rs). For two-panel navigation rules, collapsible sidebar groups, contextual overlays/inspectors, reusable component/widget layering, and design-system governance, see [ui-architecture.md](ui-architecture.md) (`ADR-008`, `ADR-009`).

## 1. Color Palette (Graphite Dark + Muted Violet)

| Category | Token | Hex | Notes |
| --- | --- | --- | --- |
| Foundation | `APP_BACKGROUND` | `#101114` | Main window canvas. |
| Foundation | `SIDEBAR_BACKGROUND` | `#141519` | Primary navigation rail and inset code boxes. |
| Foundation | `SURFACE` | `#1A1B21` | Card surface & `INPUT_BACKGROUND`. |
| Foundation | `SURFACE_ELEVATED` | `#22242C` | Secondary buttons, badges, tooltips, unavailable send. |
| Foundation | `SURFACE_HOVER` | `#292B35` | Neutral hover state. |
| Foundation | `SURFACE_PRESSED` | `#30323D` | Neutral pressed state. |
| Foundation | `SURFACE_ACTIVE` | `#302D43` | Subtle brand container border. |
| Brand | `ACCENT_PRIMARY` | `#8B7CF6` | Primary CTA fill (`<10%` of surface). |
| Brand | `ACCENT_HOVER` | `#A397FF` | Primary CTA hover. |
| Brand | `ACCENT_PRESSED` | **`#7A6BE6`** | Minimally adjusted from `#7162D9` for `#101114` AA contrast (`4.56:1` vs `4.00:1`). |
| Brand | `ACCENT_SOFT` | `#242137` | Ripple mark container background. |
| Brand | `ACCENT_SELECTION` | `#2D2944` | Active navigation item background. |
| Brand | `NAV_ACTIVE_TEXT` | `#E3DEFF` | Active navigation label (`10.69:1` on `#2D2944`). |
| Brand | `FOCUS_RING` | `#A99DFF` | `2 px` focus border on dark surfaces (`5.92–8.05:1`). |
| Brand | `FOCUS_RING_ON_ACCENT` | **`#FFFFFF`** | `2 px` focus border on `#8B7CF6` primary buttons (`3.33:1` vs `1.42:1`). |
| Typography | `TEXT_PRIMARY` | `#F1F2F5` | Primary ink (`13.83–16.87:1`). |
| Typography | `TEXT_SECONDARY` | `#A5A7B3` | Secondary ink (`6.47–7.89:1`). |
| Typography | `TEXT_MUTED` | **`#8B8E9F`** | Minimally adjusted from `#777A89` for AA `>= 4.5:1` on all dark surfaces (`4.77–5.81:1`). |
| Typography | `TEXT_ON_ACCENT` | `#101114` | Primary button foreground (`5.67:1` default, `7.58:1` hover, `4.56:1` pressed). |
| Typography | `TEXT_ACCENT` | `#A99DFF` | Accent icons, active shortcut hint, send notice (`7.32:1` on `#1A1B21`). |
| Borders | `BORDER_SUBTLE` | `#2A2C35` | Card edges & hairline row dividers. |
| Borders | `BORDER_DEFAULT` | `#343640` | Icon containers & tooltip borders. |
| Borders | `BORDER_STRONG` | **`#626679`** | Minimally adjusted from `#3A3D49` so control borders pass WCAG `>= 3.0:1` on `#1A1B21`. |
| Semantic | `ERROR` / `DESTRUCTIVE_BG` / `DESTRUCTIVE_PRESSED` | `#F17C87` / `#2D1B20` / `#392027` | Used on `Clear` ghost button hover/pressed and error/permission banners (`6.18:1` on `#2D1B20`). |
| Overlay | `OVERLAY_SCRIM` | `#101114CC` | Translucent backdrop behind blocking contextual dialogs (`permission_dialog`). |

*Reference semantic tokens reserved for later slices (not instantiated in Slice 1.2 runtime code):* `SUCCESS #56CFA0`, `WARNING #E8B86D`, `INFO #82A7F8`, `TEXT_DISABLED #5D606D`, `ACCENT_SECONDARY #B6A9FF`.

Contrast invariants are verified automatically by unit tests in `crates/pond-desktop/src/theme.rs` (`cargo test --workspace`).

## 2. Scales (Spacing, Radius, Typography)

- **Spacing (4 px base):** `4`, `8`, `12`, `16`, `20`, `24`, `32` px (`space_1`..`space_8`). Sidebar width `240 px`; default page padding `24 px`; card padding `20 px`; max content width `780 px` (`800 px` composer).
- **Radius:** `6 px` (`radius_sm` — badges, tooltips), `8 px` (`radius_md` — nav items, buttons, send icon button, inset code box), `12 px` (`radius_lg` — cards, message bubbles, empty-state mark), `16 px` (`radius_xl` — composer), `9999 px` (`radius_full` — status dots).
- **Typography (native system sans + `monospace` fallback, zero font downloads):** Hero `28 px` / 600, Page title `24 px` / 600, Section `16 px` / 600, Card title `15 px` / 600, Body/Nav/Button `14 px` (line height `21 px`), Code `13 px` monospace, Caption `12 px`, Eyebrow/Shortcut `11 px`.

## 3. Components (`crates/pond-desktop/src/components.rs`)

Current Slice 1.2 shared primitives (future page-decoupled widget extraction and contextual overlay host follow [ui-architecture.md](ui-architecture.md)):

- **Primary button:** `#8B7CF6` / `#A397FF` hover / `#7A6BE6` pressed, `#101114` foreground, `36 px` (large `44 px`), `8 px` radius, reserved `2 px` border (`#FFFFFF` on `focus_visible`, zero layout shift).
- **Secondary button:** `#22242C` / `#292B35` hover / `#30323D` pressed, `#626679` border, `#F1F2F5` text, `36 px`, `8 px` radius, `#A99DFF` focus border.
- **Ghost destructive button:** Transparent default, `#2D1B20` hover / `#392027` pressed, `#F17C87` hover foreground, `36 px`, `8 px` radius.
- **Send icon button (`send_button`):** `36×36 px`, `8 px` radius (`radius_md`), with GPUI `.tooltip(...)` in both states. Enabled state uses primary accent (`#8B7CF6` / `#A397FF` hover / `#7A6BE6` pressed, `#101114` icon, `#FFFFFF` focus ring); disabled state uses neutral `#22242C` surface, `#626679` border, and `#8B8E9F` icon without click action.
- **Navigation item, `surface_card`, `pond_mark_badge`, `page_header`, `section_header`, `status_badge`, `info_row`, multiline composer.**

## 4. Icon Strategy

- Static inline `24×24` outline SVGs (`stroke="black"`, `stroke-width="1.75"`, round caps/joins) bundled in `icons.rs` and rendered via GPUI `0.3.0`'s built-in `svg().data(...).text_color(...)` — **zero extra crates, zero runtime fetches**.
- Icons: `PondRipple`, `LayoutGrid`, `MessagesSquare`, `Settings`, `FolderOpen`, `ArrowUp`, `Trash`.
- Linking GPUI's built-in SVG path (`resvg`) adds `~1.45 MiB` to the unstripped Linux release binary (`38.1 MiB → 39.5 MiB`).

## 5. Motion, Tested Environment, and Deferred Items

- **Motion:** Static instant state transitions (hover, active/pressed, focus) with zero blocking sleeps, timers, or animation crates. Subtle GPUI hover/focus/route transitions remain deferred until a concrete UX benefit justifies them.
- **Tested environment:** CachyOS Linux (`x86_64`), Hyprland `0.57.2` (native Wayland + XWayland), `rustc 1.100.0`, `gpui 0.3.0`. Windows 11, macOS, and live AT-SPI2/Orca screen-reader verification remain `BLOCKED` / deferred.
- **Deferred visual/UX work:** Full composer text editing (cursor, selection, clipboard, IME), light theme / theme switching, live semantic badges (`success`/`warning`/`info`) once real agent/tool states arrive in later Phase 04 slices.
