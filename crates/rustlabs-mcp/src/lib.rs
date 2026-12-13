//! Minimal MCP stdio server for RustLabs themes.
//!
//! It speaks newline-delimited JSON-RPC 2.0 on stdin/stdout, so any MCP host
//! (Claude Desktop, Cursor, ...) can list, create, preview, and apply themes.
//! The server only writes validated theme JSON; it never executes generated code.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use rustlabs_design::{Theme, ThemeStore, ThemeSummary, WidgetTheme};
use serde_json::{json, Value};

pub const SCHEMA_JSON: &str = include_str!("../../../docs/schemas/rustlabs.theme-v1.schema.json");

#[derive(Debug, Clone)]
pub struct McpServer {
    store: ThemeStore,
    data_dir: PathBuf,
}

impl McpServer {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        let data_dir = data_dir.into();
        Self {
            store: ThemeStore::new(data_dir.join("themes")),
            data_dir,
        }
    }

    /// Serve newline-delimited JSON-RPC until stdin closes.
    pub fn serve_stdio(&self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let response = match serde_json::from_str::<Value>(&line) {
                Ok(request) => self.handle(request),
                Err(err) => Some(error_response(
                    Value::Null,
                    -32700,
                    format!("parse error: {err}"),
                )),
            };
            if let Some(response) = response {
                serde_json::to_writer(&mut stdout, &response)?;
                stdout.write_all(b"\n")?;
                stdout.flush()?;
            }
        }
        Ok(())
    }

    pub fn handle(&self, request: Value) -> Option<Value> {
        let id = request.get("id").cloned();
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);

        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "rustlabs-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "instructions": "Author RustLabs widget themes. Themes are declarative design tokens; they are not executable code."
            })),
            "ping" => Ok(json!({})),
            "notifications/initialized" | "notifications/cancelled" => return None,
            "tools/list" => Ok(self.tools()),
            "tools/call" => self.call_tool(&params),
            "resources/list" => Ok(self.resources()),
            "resources/read" => self.read_resource(&params),
            "prompts/list" => Ok(self.prompts()),
            "prompts/get" => self.get_prompt(&params),
            _ => Err((-32601, format!("unknown method: {method}"))),
        };

        match result {
            Ok(value) => {
                Some(json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": value }))
            }
            Err((code, message)) => Some(error_response(id.unwrap_or(Value::Null), code, message)),
        }
    }

    fn call_tool(&self, params: &Value) -> Result<Value, (i32, String)> {
        let tool_name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or((-32602, "tools/call needs a name".to_string()))?;
        let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
        let text = match tool_name {
            "theme_list" => self.theme_list()?,
            "theme_get" | "theme_export" => {
                let theme = self.theme(&arguments)?;
                serde_json::to_string_pretty(&theme).map_err(internal)?
            }
            "theme_create" | "theme_update" => {
                let theme = theme_from_arguments(&arguments)?;
                self.store
                    .save(&theme)
                    .map_err(|err| (-32602, err.to_string()))?;
                serde_json::to_string_pretty(&theme).map_err(internal)?
            }
            "theme_delete" => {
                let name = argument_name(&arguments)?;
                self.store
                    .delete(&name)
                    .map_err(|err| (-32602, err.to_string()))?;
                format!("Deleted theme \"{name}\".")
            }
            "theme_preview" | "theme_apply" => {
                let name = argument_name(&arguments)?;
                let widget = arguments
                    .get("widget")
                    .and_then(Value::as_str)
                    .unwrap_or("timer");
                let theme = self
                    .store
                    .resolve(&name)
                    .map_err(|err| (-32602, err.to_string()))?;
                if tool_name == "theme_apply" {
                    self.apply(&name)?;
                }
                let widgets: Vec<&str> = if widget == "all" {
                    vec!["timer", "alert", "dock"]
                } else {
                    widget
                        .split(',')
                        .map(str::trim)
                        .filter(|w| !w.is_empty())
                        .collect()
                };
                serde_json::to_string_pretty(&theme.css_variables_for(&widgets))
                    .map_err(internal)?
            }
            other => {
                return Err((-32602, format!("unknown tool: {other}")));
            }
        };
        Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": false }))
    }

    fn theme_list(&self) -> Result<String, (i32, String)> {
        let themes: Vec<ThemeSummary> =
            self.store.list().map_err(|err| (-32603, err.to_string()))?;
        serde_json::to_string_pretty(&themes).map_err(internal)
    }

    fn theme(&self, arguments: &Value) -> Result<Theme, (i32, String)> {
        let name = argument_name(arguments)?;
        self.store
            .resolve(&name)
            .map_err(|err| (-32602, err.to_string()))
    }

    fn apply(&self, name: &str) -> Result<(), (i32, String)> {
        std::fs::write(self.data_dir.join("active-theme.txt"), name)
            .map_err(|err| (-32603, err.to_string()))
    }

    fn tools(&self) -> Value {
        json!({ "tools": [
            tool("theme_list", "List installed RustLabs themes.", json!({
                "type": "object", "properties": {}, "additionalProperties": false
            })),
            tool("theme_get", "Read one theme as JSON.", json!({
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"],
                "additionalProperties": false
            })),
            tool("theme_create", "Create a theme from design tokens and widget overrides.", theme_schema()),
            tool("theme_update", "Replace an existing theme with the supplied definition.", theme_schema()),
            tool("theme_delete", "Delete a theme file.", json!({
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"],
                "additionalProperties": false
            })),
            tool("theme_preview", "Return CSS variables for a theme and widget.", json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "widget": { "type": "string", "default": "timer" }
                },
                "required": ["name"],
                "additionalProperties": false
            })),
            tool("theme_apply", "Make a theme active and return its CSS variables.", json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "widget": { "type": "string", "default": "timer" }
                },
                "required": ["name"],
                "additionalProperties": false
            })),
            tool("theme_export", "Return a theme as portable JSON.", json!({
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"],
                "additionalProperties": false
            }))
        ]})
    }

    fn resources(&self) -> Value {
        json!({ "resources": [
            {
                "uri": "rustlabs://schema/theme-v1",
                "name": "RustLabs theme schema",
                "description": "JSON schema for rustlabs.theme/1",
                "mimeType": "application/schema+json"
            },
            {
                "uri": "rustlabs://themes/active",
                "name": "Active RustLabs theme",
                "description": "The currently active theme",
                "mimeType": "application/json"
            }
        ]})
    }

    fn read_resource(&self, params: &Value) -> Result<Value, (i32, String)> {
        let uri = params
            .get("uri")
            .and_then(Value::as_str)
            .ok_or((-32602, "resources/read needs a uri".to_string()))?;
        let text = match uri {
            "rustlabs://schema/theme-v1" => SCHEMA_JSON.to_string(),
            "rustlabs://themes/active" => {
                let active = std::fs::read_to_string(self.data_dir.join("active-theme.txt"))
                    .unwrap_or_else(|_| "Neon Mint".to_string());
                let theme = self
                    .store
                    .resolve(active.trim())
                    .or_else(|_| self.store.resolve("Neon Mint"))
                    .or_else(|_| Ok::<Theme, rustlabs_design::ThemeError>(Theme::default()))
                    .map_err(|err| (-32603, err.to_string()))?;
                serde_json::to_string_pretty(&theme).map_err(internal)?
            }
            other => return Err((-32602, format!("unknown resource: {other}"))),
        };
        Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }] }))
    }

    fn prompts(&self) -> Value {
        json!({ "prompts": [
            {
                "name": "design_timer_theme",
                "description": "Generate a RustLabs timer theme from brand colours and a mood.",
                "arguments": [
                    { "name": "brand", "description": "Brand colours, fonts, or references", "required": true },
                    { "name": "mood", "description": "e.g. minimal, neon, cozy", "required": false }
                ]
            }
        ]})
    }

    fn get_prompt(&self, params: &Value) -> Result<Value, (i32, String)> {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        if name != "design_timer_theme" {
            return Err((-32602, format!("unknown prompt: {name}")));
        }
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        let brand = args
            .get("brand")
            .and_then(Value::as_str)
            .unwrap_or("mint and dark");
        let mood = args
            .get("mood")
            .and_then(Value::as_str)
            .unwrap_or("minimal");
        Ok(
            json!({ "description": "Create a declarative RustLabs timer theme.", "messages": [
                {
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": format!(
                            "Create a RustLabs theme with schema rustlabs.theme/1. Brand: {brand}. Mood: {mood}. \
                             Return only valid JSON with tokens such as color.text, color.accent, color.background, \
                             font.family, and a widgets.timer object with layout and timer tokens (prefix, radius, padding). \
                             Do not include executable code."
                        )
                    }
                }
            ]}),
        )
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({ "name": name, "description": description, "inputSchema": input_schema })
}

fn theme_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string" },
            "description": { "type": "string" },
            "extends": { "type": ["string", "null"] },
            "tokens": { "type": "object", "additionalProperties": { "type": "string" } },
            "widgets": {
                "type": "object",
                "additionalProperties": {
                    "type": "object",
                    "properties": {
                        "layout": { "type": "string" },
                        "tokens": { "type": "object", "additionalProperties": { "type": "string" } }
                    },
                    "additionalProperties": false
                }
            }
        },
        "required": ["name"],
        "additionalProperties": false
    })
}

fn argument_name(arguments: &Value) -> Result<String, (i32, String)> {
    arguments
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or((-32602, "theme name is required".to_string()))
}

fn theme_from_arguments(arguments: &Value) -> Result<Theme, (i32, String)> {
    let mut theme = Theme::new(argument_name(arguments)?);
    if let Some(description) = arguments.get("description").and_then(Value::as_str) {
        theme.description = description.to_string();
    }
    if let Some(parent) = arguments.get("extends").and_then(Value::as_str) {
        theme.extends = Some(parent.to_string());
    }
    theme.tokens = string_map(arguments.get("tokens"))?;
    if let Some(widgets) = arguments.get("widgets").and_then(Value::as_object) {
        for (name, value) in widgets {
            let layout = value
                .get("layout")
                .and_then(Value::as_str)
                .map(str::to_string);
            let tokens = string_map(value.get("tokens"))?;
            theme
                .widgets
                .insert(name.clone(), WidgetTheme { layout, tokens });
        }
    }
    theme.validate().map_err(|err| (-32602, err.to_string()))?;
    Ok(theme)
}

fn string_map(value: Option<&Value>) -> Result<BTreeMap<String, String>, (i32, String)> {
    let Some(object) = value.and_then(Value::as_object) else {
        return Ok(BTreeMap::new());
    };
    let mut map = BTreeMap::new();
    for (key, value) in object {
        let Some(value) = value.as_str() else {
            return Err((-32602, format!("token \"{key}\" must be a string")));
        };
        map.insert(key.clone(), value.to_string());
    }
    Ok(map)
}

fn internal(err: impl std::fmt::Display) -> (i32, String) {
    (-32603, err.to_string())
}

fn error_response(id: Value, code: i32, message: String) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Default RustLabs data directory without pulling in the OBS runtime.
pub fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("RustLabs")
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".local").join("share"))
            })
            .unwrap_or_else(std::env::temp_dir)
            .join("RustLabs")
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        std::env::temp_dir().join("RustLabs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> McpServer {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "rustlabs-mcp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        McpServer::new(root)
    }

    fn call(server: &McpServer, id: u64, method: &str, params: Value) -> Value {
        server
            .handle(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .unwrap()
    }

    #[test]
    fn initializes_and_lists_tools() {
        let server = server();
        let init = call(&server, 1, "initialize", json!({}));
        assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
        let tools = call(&server, 2, "tools/list", json!({}));
        assert!(tools["result"]["tools"].as_array().unwrap().len() >= 6);
    }

    #[test]
    fn creates_and_applies_a_theme() {
        let server = server();
        let created = call(
            &server,
            1,
            "tools/call",
            json!({
                "name": "theme_create",
                "arguments": {
                    "name": "Test",
                    "tokens": { "color.accent": "#123456" },
                    "widgets": { "timer": { "tokens": { "radius": "8px" } } }
                }
            }),
        );
        assert_eq!(created["result"]["isError"], false);
        let applied = call(
            &server,
            2,
            "tools/call",
            json!({ "name": "theme_apply", "arguments": { "name": "Test" } }),
        );
        assert_eq!(applied["result"]["isError"], false);
        assert!(applied["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("--rustlabs-timer-radius"));
        assert_eq!(
            std::fs::read_to_string(server.data_dir().join("active-theme.txt"))
                .unwrap()
                .trim(),
            "Test"
        );
    }

    #[test]
    fn rejects_unknown_methods() {
        let server = server();
        let response = server.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "nope" }));
        assert_eq!(response.unwrap()["error"]["code"], -32601);
    }
}
