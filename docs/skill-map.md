# Pond — Skill Map

**Status:** Phase 01 — Existing Skill Audit & Engineering Rules

Read-only audit mapping Pond's development areas to the user's existing Obsidian skill collections. Pond treats Obsidian as the source of truth and does not copy full skill definitions into this repository. The skills mapped here guide contributors and coding agents during development; they are **not** runtime dependencies of Pond and are distinct from Pond's planned runtime skill-loading feature.

## 1. Source of Truth & Discovery Summary

**Verified facts (read-only audit):**

- The audited skill collections reside in the configured `main` Obsidian vault under `Skills/` (unrelated personal and project vaults are excluded from this repository):
  - `Skills/Skills.md` — top-level catalog index.
  - `Skills/App Dev.md` (`Skills/app-dev/`, **30 skills**) — corresponds to `appdev`, incorporating the 15 methodology skills indexed in `Skills/Superpowers.md` (plugin version `7.0.2`).
  - `Skills/Web Dev.md` (`Skills/web-dev/`, **26 skills**) — corresponds to `webdev`.
- **Two-layer organization:** Obsidian notes store the index, summaries, metadata, and wikilinks; each note's `source:` field points to an executable local `SKILL.md` file (under `~/.agents/skills/`, `~/.claude/skills/`, or the Superpowers plugin cache).
- Audit coverage: inspected the 4 catalog indexes, 32 individual Obsidian skill notes, and 24 underlying skill/reference files (23 `SKILL.md` files and 1 native audit reference). Uninspected skills listed in Section 3 are excluded based on their catalog summaries and scope mismatch.

### Knowledge Category Distinction

- **Existing reusable skills:** Maintained in Obsidian (`main` vault) and mapped below.
- **Project-specific engineering rules:** Recorded in [engineering-rules.md](engineering-rules.md).
- **Technology-specific documentation:** Upstream docs for candidate technologies (GPUI, Lua, Goose, Docker, MCP) — fetch fresh via `context7-mcp` or official specs.
- **Potential future skills:** None created in Phase 01; defer until genuine recurring gaps justify them.
- **Research / validation items:** Tracked in Section 5 for Phase 02.

## 2. Skill Capability Mapping

Only inspected skills relevant to Pond are mapped below. Paths refer to notes in the `main` Obsidian vault.

### Directly Reusable

| Development Area | Existing Skill / Source | Collection | Relevance | Recommended Usage | Important Limitations |
| --- | --- | --- | --- | --- | --- |
| Architecture & clean code | `code-standards` (`Skills/app-dev/code-standards.md`) | App Dev | High | SRP, KISS, YAGNI, and avoiding premature abstraction inside modules. | Examples are OOP/TypeScript; references a `naming-conventions` skill not present in the catalog. |
| Dead code & unused dependencies | `dead-code-cleanup` (`Skills/app-dev/dead-code-cleanup.md`) | App Dev | High | Approval-gated cleanup workflow using 2+ independent evidence signals and small verified batches. | Covers Rust (`cargo build`, `cargo udeps`) among other stacks; do not run before source code exists. |
| Testing & TDD | `test-driven-development` (`Skills/app-dev/test-driven-development.md`) | App Dev / Superpowers | High | Red-green-refactor cycle for Pond Core domain logic, adapters, and bug fixes. | Throwaway validation prototypes require an explicit exception; keep them isolated and require explicit review plus tests before promoting any code into production. |
| Debugging | `systematic-debugging` (`Skills/app-dev/systematic-debugging.md`) | App Dev / Superpowers | High | Root-cause investigation and boundary instrumentation across multi-component flows. | None specific to Pond. |
| Verification gates | `verification-before-completion` (`Skills/app-dev/verification-before-completion.md`) | App Dev / Superpowers | High | Require fresh command output before claiming builds, tests, or tasks complete. | None specific to Pond. |
| Git isolation | `using-git-worktrees` (`Skills/app-dev/using-git-worktrees.md`) | App Dev / Superpowers | High | Detect existing isolation and manage feature worktrees cleanly. | Requires user consent before creating worktrees when not already instructed. |
| Branch integration | `finishing-a-development-branch` (`Skills/app-dev/finishing-a-development-branch.md`) | App Dev / Superpowers | High | Structured verification and merge/PR/keep decision after green tests. | Requires an established test command. |
| Code review workflow | `requesting-code-review` (`Skills/app-dev/requesting-code-review.md`), `receiving-code-review` (`Skills/app-dev/receiving-code-review.md`) | App Dev / Superpowers | High | Dispatch scoped reviews before merging; evaluate feedback technically before implementing. | None specific to Pond. |
| Feature design & planning | `brainstorming` (`Skills/app-dev/brainstorming.md`), `writing-plans` (`Skills/app-dev/writing-plans.md`) | App Dev / Superpowers | High | Shape designs and step-by-step plans before writing implementation code. | `writing-plans` defaults to `docs/superpowers/plans/`; override to Pond's `docs/` convention. Two local copies exist (Superpowers bundle and `~/.agents/skills/`). `brainstorming` assessed from Obsidian catalog note only; inspect full `SKILL.md` before relying on details. |
| Library documentation lookup | `context7-mcp` (`Skills/app-dev/context7-mcp.md`) | App Dev | High | Fetch current upstream docs for candidate libraries instead of relying on stale training data. | Coverage for niche/fast-moving crates (e.g., GPUI) must be verified per query. |
| Technical writing hygiene | `no-ai-slop` (`Skills/app-dev/no-ai-slop.md`) | App Dev | Medium | Keep Pond docs direct, specific, and free of filler prose. | Editing guidelines only; not a technical reference. |
| Future skill authoring | `writing-skills` (`Skills/app-dev/writing-skills.md`) | App Dev / Superpowers | Low (later) | Use only if a genuine recurring Pond gap justifies authoring a new skill later. | Deferred; no new skills in Phase 01. Assessed from Obsidian catalog note only; inspect full `SKILL.md` before relying on details. |

### Reusable With Context

| Development Area | Existing Skill / Source | Collection | Relevance | Recommended Usage | Important Limitations |
| --- | --- | --- | --- | --- | --- |
| Comprehensive code review rubric | `code-review` (`Skills/app-dev/code-review.md`) | App Dev | High | Reuse severity tiers (`CRITICAL`–`LOW`) and review categories (security, quality, performance, maintainability). | Hardcodes Claude/Gemini agent delegation; adapt OWASP web checks to desktop, IPC, and sandbox risks. |
| Diff & comment hygiene | `remove-ai-slop` (`Skills/app-dev/remove-ai-slop.md`), `unslop` (`Skills/app-dev/unslop.md`) | App Dev | Medium | Reuse redundant-comment, unused-variable, and single-use-temp cleanup heuristics. | `unslop` includes Vue/Nuxt/Tailwind normalization; `remove-ai-slop` references TS `any`. Ignore web/TS specifics. |
| Design tokens & component APIs | `design-system` (`Skills/web-dev/design-system.md`) | Web Dev | High | Reuse 3-tier token hierarchy (primitive → semantic → component), spacing, and type scale concepts. | Uses CSS custom properties and Storybook examples; translate to native theme structs. |
| Visual system & restraint | `designing-frontend-interfaces` (`Skills/web-dev/designing-frontend-interfaces.md`), `kill-ai-slop` (`Skills/web-dev/kill-ai-slop.md`) | Web Dev | High | Reuse the 8-line Design Brief (especially `Restraint`), locked token discipline, and anti-slop visual rules. | Web CSS token blocks and `kill-ai-slop`'s Node scanner target HTML/JS/CSS/Markdown, not native desktop UI code. |
| UX flows & component states | `designing-user-experience` (`Skills/web-dev/designing-user-experience.md`) | Web Dev | High | Reuse flow branching, full State Matrix (empty/loading/partial/error/permission), validation timing, and destructive confirmation/undo. | Mobile touch/input-type guidance does not apply directly to desktop apps. |
| UI critique & refinement | `impeccable` (`Skills/web-dev/impeccable.md`) | Web Dev | Medium | Reuse **Operate** mode mindset and `distill`, `clarify`, `harden`, `critique` concepts. | Its CLI, browser `live` mode, and `audit.native.md` target web/iOS/Android only (not Windows/Linux desktop or GPUI). Avoid `bolder`/`overdrive` aesthetics. |
| UX priority & density reference | `ui-ux-pro-max` (`Skills/web-dev/ui-ux-pro-max.md`) | Web Dev | Medium | Conceptual UX priority table and reference patterns across desktop stacks (`wpf`, `winui`, `avalonia`, `swiftui`). | No GPUI/Rust stack; `pro-rules.md` targets mobile/native apps; includes GSAP/web defaults not suited for Pond. |
| Accessibility principles | `building-accessible-interfaces` (`Skills/web-dev/building-accessible-interfaces.md`) | Web Dev | High | Reuse keyboard-first operation, roving focus, visible focus rings, focus restoration, WCAG AA contrast, and reduced-motion principles. | HTML/ARIA/DOM element rules must be translated to native desktop focus and accessibility APIs. |
| UI mockups (optional) | `figcraft` (`Skills/web-dev/figcraft.md`) | Web Dev | Low (optional) | Use only if UI designs are authored in `.figcraft` files with a user-started control port. | Requires running FigCraft externally; not required for architecture or code. |
| Agent execution helpers (optional) | `executing-plans`, `subagent-driven-development`, `dispatching-parallel-agents`, `find-skills` (`Skills/app-dev/`) | App Dev | Low–Medium | Optional workflow helpers when executing approved multi-step plans or discovering future skills. | Harness/agent-specific; not Pond product requirements. Assessed from Obsidian catalog notes only; inspect full `SKILL.md` before relying on details. |

## 3. Not Currently Applicable (Outside Pond MVP Scope)

Listed from catalog indexes without deep inspection where the scope is clearly outside native desktop MVP:

- **Web frameworks & browser platform:** `Skills/web-dev/` — `astro`, `astro-builder`, `modern-web-guidance`, `webdev-skill-orchestrator`, `web-technique-to-skill`.
- **Web animation & CSS visual effects:** `Skills/web-dev/` — `gsap-core`, `gsap-timeline`, `gsap-scrolltrigger`, `gsap-plugins`, `gsap-react`, `gsap-frameworks`, `gsap-performance`, `gsap-utils`, `cinematic-scroll-storytelling`, `progressive-blur`.
- **Browser E2E & screenshot capture:** `Skills/web-dev/` — `playwright-cli`, `stitched-full-page-capture`.
- **Unrelated tooling & harness internals:** `Skills/app-dev/` — `opencode`, `report`, `orchestration-workflow`, `pinokio`, `linux-cleanup`, `wordcraft`, `docx`, `using-superpowers`, `diagnosing-superpowers`; `Skills/web-dev/` — `superdesign`.

## 4. Overlaps and Conflict Resolution

No Obsidian notes were modified. Resolve overlaps during Pond development using the precedence order in [engineering-rules.md](engineering-rules.md):

| Overlap / Conflict | Affected Sources | Simplest Resolution for Pond |
| --- | --- | --- |
| Overlapping cleanup guidance (4 skills) | `dead-code-cleanup`, `remove-ai-slop`, `unslop`, `kill-ai-slop` | Use `dead-code-cleanup` for evidence-backed unused code/deps, `remove-ai-slop` for per-diff comment/variable hygiene, and `kill-ai-slop` principles (not its web scanner) for visual/copy restraint. Ignore Vue/Nuxt/Tailwind parts of `unslop`. |
| Overlapping UI/UX systems (5 skills) | `design-system`, `designing-frontend-interfaces`, `designing-user-experience`, `ui-ux-pro-max`, `impeccable` | Do not generate competing `MASTER.md`, `PRODUCT.md`/`DESIGN.md`, and CSS `:root` files. Use one Pond token & state spec informed by `design-system` (tokens), `designing-user-experience` (state matrix), `designing-frontend-interfaces` (Restraint brief), and `impeccable` Operate mode. Exclude marketing/`bolder`/`overdrive` flair. |
| Code review delegation & web security framing | `code-review` vs. `requesting-code-review` / `receiving-code-review` | Use `requesting-code-review` / `receiving-code-review` for workflow and `code-review` only for its severity rubric and checklist. Ignore hardcoded Claude/Gemini delegation and replace web OWASP focus with desktop/IPC/sandbox/MCP security. |
| TDD strictness vs. exploratory validation | `test-driven-development` vs. Phase 02 validation spikes | Enforce TDD on Pond Core, adapters, and bug fixes; keep throwaway validation prototypes isolated and require explicit review plus automated tests before any code is promoted into production. |
| "Duplication Over Coupling" vs. adapter boundaries | `code-standards` (3-use-case rule) vs. Pond architecture | Apply `code-standards`'s simplicity rule *inside* modules; preserve explicit interfaces at Pond's required architectural boundaries (engine adapter, sandbox, messaging channel, Desktop ↔ Core). |
| OOP/TypeScript assumptions & missing link | `code-standards` (TS classes, missing `naming-conventions`) | Apply SOLID/KISS/YAGNI conceptually using composition and idiomatic conventions of the validated implementation language. |
| Duplicate `writing-plans` & plan path | `Skills/app-dev/writing-plans.md` (Superpowers bundle vs. `~/.agents/skills/`) | Use the Superpowers bundle copy when running that workflow; override its default `docs/superpowers/plans/` directory to follow Pond's `docs/` structure. |

## 5. Coverage Gap Analysis

All items below are **verified coverage gaps**, not access limitations — read-only access to the `main` Obsidian vault and local `SKILL.md` files succeeded. Vault searches confirmed zero dedicated coverage for Rust, Lua, desktop packaging, local IPC, Goose, Docker sandboxing, background services, MCP client lifecycle, and agent permission management.

| Gap Area | Evidence & Impact | Knowledge Type | Recommended Action |
| --- | --- | --- | --- |
| GPUI-specific architecture & cross-platform behavior | No GPUI/Rust skill exists; high risk across Windows and Linux rendering, layout, and API stability. | Tech docs & validation | **Validate with a prototype** |
| Lua integration & sandboxing | No Lua embedding skill exists; safety and MVP necessity are unverified. | Validation | **Validate with a prototype** |
| Native desktop design patterns | Existing UI/UX skills target web or iOS/Android; windowing, command palettes, multi-pane splits, shortcuts, and high-DPI lack native desktop guidance. | Project reference (adapted UX) | **Create a project-specific reference later** |
| Desktop packaging & distribution | No packaging skill exists for Windows, Linux, or macOS installers/binaries and external runtime dependencies. | Tech docs & research | **Research first** |
| Local IPC & Desktop-to-Core process model | No IPC guidance exists; affects whether Core runs in-process or as a local daemon. | Research & validation | **Research first** |
| Agent engine adapters (Goose contract) | No adapter design, streaming event, or cancellation skill exists. | Validation | **Validate with a prototype** |
| Sandbox lifecycle (Docker / alternatives) | No container detection, mount isolation, orphan cleanup, or fallback guidance exists. | Validation | **Validate with a prototype** |
| Background services & task scheduling | No OS service/daemon lifecycle, sleep/wake recovery, or headless Telegram listener guidance exists. | Research | **Research first** |
| MCP client lifecycle & tool brokering | No MCP client/session/error/transport skill exists (`context7-mcp` only teaches calling Context7). | Tech docs & research | **Research first** |
| Agent permission management & desktop security | Existing review checklists cover web OWASP, not host filesystem, command execution, MCP tool gating, secrets storage, or Telegram allowlisting. | Project reference | **Create a project-specific reference later** |
| Rust workspace & dependency practices | Only `dead-code-cleanup` mentions `cargo build`/`cargo udeps`; no broader Rust engineering skill exists. | Tech docs / project reference | **Defer** |
