# rustlabs-mcp

MCP stdio server for RustLabs themes. It speaks newline-delimited JSON-RPC on
stdin/stdout and writes only validated `rustlabs.theme/1` files.

```bash
cargo run -p rustlabs-mcp -- --data-dir ~/.local/share/RustLabs
```

Use the same data directory as the app (`%LOCALAPPDATA%\RustLabs` on Windows,
`~/.local/share/RustLabs` on Linux). Themes live in `themes/`; the active theme
name is stored in `active-theme.txt`.

Tools:

- `theme_list`
- `theme_get`
- `theme_create`
- `theme_update`
- `theme_delete`
- `theme_preview` (returns CSS variables)
- `theme_apply` (writes `active-theme.txt`)
- `theme_export`

Example Claude Desktop entry:

```json
{
  "mcpServers": {
    "rustlabs": {
      "command": "/path/to/rustlabs-mcp",
      "args": ["--data-dir", "/home/you/.local/share/RustLabs"]
    }
  }
}
```

The server never executes generated code. If HTML/CSS templates are added later,
they must be sandboxed separately; the current schema is declarative JSON only.
