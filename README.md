# Pond

Pond is a lightweight, native AI agent workspace built around your existing tools.

**Status:** Phase 04 Slice 4 — Native application foundation, visual design system, non-secret TOML config/state, session lifecycle/JSONL transcript store, and engine-independent `AgentAdapter` + deterministic `MockAdapter` in `pond-core`. Real Goose/ACP integration is deferred to Slice 5.

## Development Setup (Linux)

Prerequisites:
- `rustup` (uses [rust-toolchain.toml](rust-toolchain.toml), pinned to `1.100.0`).
- Linux desktop graphics and windowing libraries (`fontconfig`, `wayland`, `libxkbcommon`, `libxcb`, `libxkbcommon-x11`, Vulkan loader/driver) plus a Wayland or X11 session.

Run tests and launch:

```bash
cargo test --workspace
cargo run -p pond-desktop
```

*Note:* End-user packaging, Windows, and macOS builds are not yet verified.

## Documentation

- [Project Brief](docs/project-brief.md)
- [Architecture Decisions](docs/architecture-decisions.md)
- [Architecture Overview](docs/architecture-overview.md)
- [External Tool Integration Boundaries](docs/tool-integration.md)
- [Engineering Rules](docs/engineering-rules.md)
- [Visual Design System](docs/design-system.md)
- [UI & Widget Architecture](docs/ui-architecture.md)
- [UI Implementation Gap Analysis](docs/ui-implementation-gap-analysis.md)
- [Configuration & State Boundaries](docs/configuration.md)
- [Session Lifecycle & Transcript Boundaries](docs/session-transcript.md)
- [Agent Adapter Architecture](docs/agent-adapter.md)
- [Phase 04 Plan](docs/phase-04-plan.md)
