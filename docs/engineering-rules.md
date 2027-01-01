# Pond — Engineering Rules

**Status:** Phase 01 — Existing Skill Audit & Engineering Rules

Practical rules governing Pond's design, implementation, review, and verification. These rules complement the scope in [project-brief.md](project-brief.md) and reference reusable external skills mapped in [skill-map.md](skill-map.md) rather than duplicating them. Mapped development skills serve only as guidance for contributors and coding agents — they are not runtime dependencies of Pond.

## 1. Rule Precedence

When guidance conflicts across instructions, project docs, or external skills, resolve using this order (highest wins):

1. Explicit user instructions.
2. Pond project requirements ([project-brief.md](project-brief.md)).
3. Validated technology constraints.
4. Relevant application-development skills (`Skills/App Dev.md`).
5. General software-development skills (`Skills/Web Dev.md`, where applicable to native desktop).
6. General best practices.

## 2. Architecture

- Maintain explicit module boundaries between presentation (Pond Desktop), orchestration (Pond Core), agent engine adapters, sandbox runtime, integrations (skills, MCP, messaging channels), and persistent state.
- Keep Pond Core runnable and testable independently of the desktop UI.
- Enforce replaceable engine adapter contracts. Do not leak engine-specific types, CLI formats, or error structures into Pond Core or Pond Desktop.
- Use minimal justified abstractions: define interfaces at genuine architectural boundaries (e.g., engine adapters, sandbox runtime, messaging channels), and avoid speculative abstractions inside modules until concrete reuse justifies them.
- Avoid introducing frameworks, runtimes, or background services without a documented technical reason and validation step.

## 3. Code Quality

- Write readable, maintainable code organized into small, cohesive modules with clear single responsibilities.
- Reuse existing code and patterns without premature generalization; avoid copy-paste drift across boundaries while keeping unrelated contexts decoupled.
- Do not retain dead, unreachable, or commented-out code. Audit unused symbols and dependencies with independent evidence before removing them in verified batches.
- Never present placeholder or stubbed functionality as complete. Omit unbuilt code paths or mark intentional stubs explicitly.
- Handle and propagate errors explicitly across module boundaries; never silently swallow failures.
- Use meaningful, domain-accurate names. Add comments to explain *why* (constraints, invariants, workarounds), not to restate what the code does.
- Keep the dependency footprint minimal and justify every added package or crate.

## 4. UI/UX

- Design native-first for operational utility: prioritize scanability, clarity, and low interaction friction over decorative web or marketing flair.
- Define a three-tier design token system (primitive → semantic → component) translated into native theme structures; avoid raw ad-hoc values in components.
- Build Pond as a Linear-inspired two-panel desktop shell (left sidebar with independently collapsible navigation groups + adaptive main content panel; no permanent third panel). Present additional detail via contextual overlays, dialogs, or optional dismissible inspectors ([ui-architecture.md](ui-architecture.md), `ADR-008`).
- Build reusable, page-decoupled UI primitives and composable widgets driven by explicit data contracts and shared design tokens; avoid duplicating equivalent UI behavior, while extracting abstractions only when backed by real reuse or a clear domain-contract boundary (`ADR-009`).
- Ensure reusable UI components provide explicit state coverage: empty (first use, no results, cleared), loading and refresh, partial failure, recoverable and permission errors, and confirmation or undo for destructive actions.
- Keep visual noise minimal. Avoid unmotivated gradients, glowing indicators, nested card clutter, badge spam, and decorative animation.
- Establish clear visual and typographic hierarchy with accessible contrast (target WCAG AA: 4.5:1 for body text, 3:1 for UI boundaries and focus indicators).
- Design for keyboard-first accessibility: logical tab order, visible focus indicators, roving focus inside composite widgets, `Escape` to dismiss, and focus restoration when dialogs close.
- Support responsive desktop window behavior across resizing, split layouts, and high-DPI displays; virtualize or paginate large logs and lists.
- Maintain consistent interaction patterns and respect OS conventions where helpful across Windows, Linux, and macOS.

## 5. Performance

- Never block the UI thread with agent engine calls, sandbox commands, disk I/O, or network operations.
- Prefer lazy initialization where justified (optional adapters, heavy integrations, external runtimes).
- Avoid unnecessary polling and redundant recomputation; prefer event-driven updates or streaming where supported.
- Measure before optimizing. Track resource-intensive operations (agent executions, container lifecycle, large log rendering).
- Do not make unsupported performance claims or invent benchmark targets without actual measurements.

## 6. Security

- Enforce explicit permission boundaries around filesystem access, host commands, sandbox mounts, MCP tools, and messaging channels.
- Apply least privilege by default and use safe, restrictive configuration defaults.
- Never hardcode secrets, API keys, or tokens in source code, logs, or committed configuration.
- Validate all untrusted external inputs (MCP tool arguments and responses, Telegram messages, external skill files, user configuration).
- Maintain strict separation between isolated agent execution environments and host resources.
- Make sensitive or destructive actions transparent and gated by explicit human approval.
- Never perform automatic tool/dependency installation or permission escalation without explicit user approval.

## 7. Testing and Verification

- Test meaningful behavior and boundary invariants rather than implementation trivia.
- Validate critical boundaries: Desktop ↔ Core, engine adapters, sandbox lifecycle, MCP/channel permission gates, and persistent state.
- Apply test-first discipline (TDD) for Pond Core domain logic, adapters, and bug fixes. Exploratory validation prototypes (such as Phase 02 spikes) are an explicit exception: keep them isolated (on a dedicated spike branch, worktree, or clearly marked non-production location) and never silently merge or promote them into production code without explicit review, conformance to these engineering rules, and automated tests.
- Run applicable build, lint, and test commands and inspect fresh output before claiming any work is complete, fixed, or passing.
- Document environmental or platform limitations honestly (such as untested OS targets). Never claim unperformed verification.

## 8. Git Workflow

- Keep `main` as the stable integration branch.
- Use scoped feature branches and isolated Git worktrees for substantial feature development.
- Keep commits and diffs focused on the task; avoid unrelated modifications or formatting churn.
- Review changes before merging into `main` and require applicable quality gates (build, lint, tests) to pass.
- Never force-push, reset shared branches, or rewrite shared history without explicit approval.
