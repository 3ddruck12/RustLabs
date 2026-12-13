//! Universal design tokens for RustLabs widgets.
//!
//! A theme is data, never executable code. The same theme document drives the
//! Angular editor and OBS browser-source overlays, so a timer looks identical in
//! the app and on stream. Timers are the first consumer; alerts, docks, and
//! future widgets use the same schema.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SCHEMA_ID: &str = "rustlabs.theme/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    pub schema: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Optional parent theme in the same store. Tokens and widget styles inherit.
    #[serde(default)]
    pub extends: Option<String>,
    #[serde(default)]
    pub tokens: BTreeMap<String, String>,
    #[serde(default)]
    pub widgets: BTreeMap<String, WidgetTheme>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetTheme {
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub tokens: BTreeMap<String, String>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSummary {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("could not read or write the theme: {0}")]
    Io(#[from] std::io::Error),
    #[error("theme JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported theme schema \"{0}\"; expected \"{SCHEMA_ID}\"")]
    Schema(String),
    #[error("theme names must not be empty and may only contain letters, numbers, spaces, dots, dashes and underscores")]
    InvalidName,
    #[error("theme \"{0}\" was not found")]
    NotFound(String),
    #[error("theme \"{0}\" extends missing theme \"{1}\"")]
    MissingParent(String, String),
    #[error("theme inheritance contains a cycle at \"{0}\"")]
    Cycle(String),
}

impl Theme {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            schema: SCHEMA_ID.to_string(),
            name: name.into(),
            description: String::new(),
            extends: None,
            tokens: BTreeMap::new(),
            widgets: BTreeMap::new(),
        }
    }

    pub fn validate(&self) -> Result<(), ThemeError> {
        if self.schema != SCHEMA_ID {
            return Err(ThemeError::Schema(self.schema.clone()));
        }
        validate_name(&self.name)?;
        if let Some(parent) = &self.extends {
            validate_name(parent)?;
        }
        for widget in self.widgets.keys() {
            if widget.is_empty()
                || !widget
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
            {
                return Err(ThemeError::InvalidName);
            }
        }
        Ok(())
    }

    /// Flatten base and widget tokens into CSS custom properties.
    ///
    /// Base `color.accent` becomes `--rustlabs-color-accent`; widget
    /// `timer.radius` becomes `--rustlabs-timer-radius`.
    pub fn css_variables(&self, widget: &str) -> Vec<(String, String)> {
        self.css_variables_for(&[widget])
    }

    /// Flatten the base tokens and several widget token sets at once.
    ///
    /// Later widgets win when they define the same variable, so callers should
    /// list the most specific widget last.
    pub fn css_variables_for(&self, widgets: &[&str]) -> Vec<(String, String)> {
        let mut variables: Vec<(String, String)> = self
            .tokens
            .iter()
            .map(|(key, value)| (css_variable(key), value.clone()))
            .collect();
        for widget in widgets {
            if let Some(style) = self.widgets.get(*widget) {
                variables.extend(
                    style.tokens.iter().map(|(key, value)| {
                        (css_variable(&format!("{widget}.{key}")), value.clone())
                    }),
                );
            }
        }
        variables
    }
}

impl Default for Theme {
    fn default() -> Self {
        let mut theme = Theme::new("Neon Mint");
        theme.description = "Default RustLabs streaming theme.".into();
        for (key, value) in [
            ("color.text", "#e6edf3"),
            ("color.muted", "#8b98a5"),
            ("color.accent", "#84dc3d"),
            ("color.background", "rgba(8, 12, 18, 0.78)"),
            ("font.family", "Inter, sans-serif"),
        ] {
            theme.tokens.insert(key.into(), value.into());
        }
        theme.widgets.insert(
            "timer".into(),
            WidgetTheme {
                layout: Some("pill".into()),
                tokens: BTreeMap::from([
                    ("prefix".into(), "LIVE".into()),
                    ("radius".into(), "999px".into()),
                    ("padding".into(), "8px 14px".into()),
                    ("shadow".into(), "0 8px 30px rgba(0, 0, 0, 0.35)".into()),
                ]),
            },
        );
        theme.widgets.insert(
            "alert".into(),
            WidgetTheme {
                layout: Some("card".into()),
                tokens: BTreeMap::from([
                    ("radius".into(), "14px".into()),
                    ("padding".into(), "18px 22px".into()),
                    ("background".into(), "rgba(8, 12, 18, 0.82)".into()),
                    ("border".into(), "1px solid rgba(132, 220, 61, 0.45)".into()),
                    ("shadow".into(), "0 18px 50px rgba(0, 0, 0, 0.45)".into()),
                ]),
            },
        );
        theme.widgets.insert(
            "dock".into(),
            WidgetTheme {
                layout: Some("panel".into()),
                tokens: BTreeMap::from([
                    ("background".into(), "#12181f".into()),
                    ("radius".into(), "8px".into()),
                    (
                        "border".into(),
                        "1px solid rgba(255, 255, 255, 0.06)".into(),
                    ),
                    ("padding".into(), "6px 12px 8px".into()),
                ]),
            },
        );
        theme
    }
}

#[derive(Debug, Clone)]
pub struct ThemeStore {
    root: PathBuf,
}

impl ThemeStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn list(&self) -> Result<Vec<ThemeSummary>, ThemeError> {
        let mut themes = Vec::new();
        if !self.root.is_dir() {
            return Ok(themes);
        }
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let theme = read_theme(&path)?;
            if theme.validate().is_ok() {
                themes.push(ThemeSummary {
                    name: theme.name,
                    description: theme.description,
                });
            }
        }
        themes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(themes)
    }

    pub fn load(&self, name: &str) -> Result<Theme, ThemeError> {
        validate_name(name)?;
        let path = self.root.join(format!("{name}.json"));
        if !path.is_file() {
            return Err(ThemeError::NotFound(name.to_string()));
        }
        let theme = read_theme(&path)?;
        theme.validate()?;
        Ok(theme)
    }

    /// Load a theme and merge its `extends` chain into one flat document.
    pub fn resolve(&self, name: &str) -> Result<Theme, ThemeError> {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut current = name.to_string();
        loop {
            if !seen.insert(current.clone()) {
                return Err(ThemeError::Cycle(current));
            }
            let theme = self.load(&current)?;
            let parent = theme.extends.clone();
            chain.push(theme);
            match parent {
                Some(parent) => current = parent,
                None => break,
            }
        }

        let mut resolved = Theme::new(name);
        for theme in chain.into_iter().rev() {
            resolved.description = theme.description;
            resolved.tokens.extend(theme.tokens);
            for (widget, style) in theme.widgets {
                let entry = resolved.widgets.entry(widget).or_insert(WidgetTheme {
                    layout: None,
                    tokens: BTreeMap::new(),
                });
                if style.layout.is_some() {
                    entry.layout = style.layout;
                }
                entry.tokens.extend(style.tokens);
            }
        }
        resolved.validate()?;
        Ok(resolved)
    }

    pub fn save(&self, theme: &Theme) -> Result<(), ThemeError> {
        theme.validate()?;
        std::fs::create_dir_all(&self.root)?;
        let path = self.root.join(format!("{}.json", theme.name));
        let text = serde_json::to_string_pretty(theme)?;
        std::fs::write(path, text)?;
        Ok(())
    }

    pub fn delete(&self, name: &str) -> Result<(), ThemeError> {
        validate_name(name)?;
        let path = self.root.join(format!("{name}.json"));
        if !path.is_file() {
            return Err(ThemeError::NotFound(name.to_string()));
        }
        std::fs::remove_file(path)?;
        Ok(())
    }
}

fn read_theme(path: &Path) -> Result<Theme, ThemeError> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

fn validate_name(name: &str) -> Result<(), ThemeError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 120 || trimmed != name {
        return Err(ThemeError::InvalidName);
    }
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(ThemeError::InvalidName);
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '.' | '-' | '_'))
    {
        return Err(ThemeError::InvalidName);
    }
    Ok(())
}

fn css_variable(key: &str) -> String {
    let slug: String = key
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!("--rustlabs-{}", slug.trim_matches('-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> ThemeStore {
        let root =
            std::env::temp_dir().join(format!("rustlabs-design-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        ThemeStore::new(root)
    }

    #[test]
    fn round_trips_a_universal_theme() {
        let store = temp_store("roundtrip");
        let mut theme = Theme::new("Neon Mint");
        theme.tokens.insert("color.accent".into(), "#84dc3d".into());
        theme.widgets.insert(
            "timer".into(),
            WidgetTheme {
                layout: Some("pill".into()),
                tokens: BTreeMap::from([("radius".into(), "999px".into())]),
            },
        );
        store.save(&theme).unwrap();
        let loaded = store.load("Neon Mint").unwrap();
        assert_eq!(loaded, theme);
        let variables = loaded.css_variables("timer");
        assert!(variables.contains(&("--rustlabs-timer-radius".into(), "999px".into())));
        assert!(variables.contains(&("--rustlabs-color-accent".into(), "#84dc3d".into())));
    }

    #[test]
    fn resolves_parent_tokens() {
        let store = temp_store("extends");
        let mut base = Theme::new("Base");
        base.tokens.insert("color.text".into(), "#fff".into());
        store.save(&base).unwrap();
        let mut child = Theme::new("Child");
        child.extends = Some("Base".into());
        child.tokens.insert("color.accent".into(), "#0f0".into());
        store.save(&child).unwrap();
        let resolved = store.resolve("Child").unwrap();
        assert_eq!(resolved.tokens.get("color.text").unwrap(), "#fff");
        assert_eq!(resolved.tokens.get("color.accent").unwrap(), "#0f0");
    }

    #[test]
    fn rejects_path_traversal_and_unknown_schema() {
        let store = temp_store("bad");
        assert!(store.load("../secret").is_err());
        let mut theme = Theme::new("Bad");
        theme.schema = "other/2".into();
        assert!(matches!(theme.validate(), Err(ThemeError::Schema(_))));
    }

    #[test]
    fn bundled_example_theme_is_valid() {
        let theme: Theme = serde_json::from_str(include_str!(
            "../../../docs/schemas/examples/neon-mint.json"
        ))
        .unwrap();
        assert!(theme.validate().is_ok());
    }
}
