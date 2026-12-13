# ADR 0004 — Universal design kit and MCP authoring

Date: 2026-12-13

## Context

The timer needs a design that can be customized without editing Rust or Angular
code. Streamlabs-style widgets (timers, alerts, docks, overlays) share the same
visual language, so a timer-only theme format would become duplicated and
inconsistent immediately.

AI clients (Claude Desktop, Cursor, other MCP hosts) can help create designs, but
the application must not depend on a particular client and must not execute
arbitrary generated code.

## Decision

### One design layer for all widgets

Add `crates/rustlabs-design` with the versioned schema id `rustlabs.theme/1`.
A theme is declarative JSON:

- design tokens: colors, typography, spacing, radius, shadows, opacity
- optional widget overrides keyed by widget id (`timer`, `alerts`, `docks`, ...)
- `extends` for theme inheritance
- no executable code

Both the Angular UI and stream overlays consume the same tokens as CSS custom
properties, so the editor preview matches the broadcast output.

### Timer is the first consumer, not the schema owner

The timer has two modes:

- `uptime`: elapsed time since the output actually went live
- `countdown`: time remaining for Starting Soon / BRB

The backend owns the clock. The UI and the future browser-source overlay are
pure renderers.

### MCP is an authoring bridge

Add `crates/rustlabs-mcp`, a standalone stdio MCP server. It exposes:

- tools: `theme.list`, `theme.get`, `theme.create`, `theme.update`,
  `theme.preview`, `theme.apply`, `theme.export`
- resources: the theme schema, bundled sample themes, brand token docs
- prompts: brand-to-theme generation and widget-specific variants

The server reads and writes only validated theme files under
`~/.local/share/RustLabs/themes/`. The Tauri app watches that directory and
reloads the active theme. The MCP server never calls OBS or the runtime
directly.

### Safety

- Themes are data, not code.
- If HTML/CSS templates are added later, they run in a sandbox with an allowlist
  and no network access.
- Write tools require explicit user action in the MCP host.
- The schema is versioned so old themes keep loading.

## Consequences

- Positive: timers, alerts, docks, and overlays share one theme format.
- Positive: AI clients can design themes without touching app code.
- Positive: the runtime stays independent of any one AI client or hosted service.
- Negative: a theme schema and migration path must be maintained.
- Negative: sandboxed HTML/CSS templates are significant extra work; v1 starts
  with declarative tokens only.
