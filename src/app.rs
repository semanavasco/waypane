//! Application configuration parsed from `waypane.app{ ... }`.

use std::path::{Path, PathBuf};

use mlua::{Lua, Table, UserData};

use crate::{
    error::{ConfigError, Error, Result, Segment},
    lua::opts::{StrictBool, TableExt},
};

/// Top-level application configuration returned by a user's Lua config via `waypane.app{ ... }`.
#[derive(Debug)]
pub struct App {
    /// Validated D-Bus application ID (explicit or derived from the config filename).
    pub id: String,
    /// Optional human-readable application name.
    pub name: Option<String>,
    /// Optional CSS stylesheet path, resolved relative to the config file's directory.
    pub style: Option<PathBuf>,
    /// Whether to load waypane's reset stylesheet to neutralise the default GTK theme.
    pub reset_css: bool,
}

impl UserData for App {}

impl App {
    /// Parse an [`App`] from the Lua options table passed to `waypane.app{ ... }`.
    ///
    /// When `id` is omitted, a valid D-Bus ID is derived from `config_path`'s filename stem as
    /// `io.github.waypane.<sanitized_stem>`. Relative `style` paths are resolved against
    /// `config_path`'s parent directory.
    pub fn new(lua: &Lua, opts: Table, config_path: Option<&Path>) -> Result<Self> {
        let id = match opts.maybe::<String>(lua, "id")? {
            Some(id) => {
                if gtk4::gio::Application::id_is_valid(&id) {
                    id
                } else {
                    return Err(Error::Config(ConfigError {
                        location: None,
                        path: vec![Segment::Field("id".into())],
                        msg: "invalid application ID".into(),
                        hint: Some(
                            "Application IDs must be in reverse domain name format, e.g. 'com.example.MyApp'"
                                .into(),
                        ),
                    }));
                }
            }
            None => {
                let id = derive_app_id(config_path);
                tracing::info!("No application ID provided, using derived ID: {id}");
                id
            }
        };

        let name = opts.maybe(lua, "name")?;
        let style = opts.maybe::<String>(lua, "style")?.map(|s| {
            config_path
                .and_then(Path::parent)
                .map(|dir| dir.join(&s))
                .unwrap_or_else(|| PathBuf::from(s))
        });
        let reset_css = opts.opt(lua, "reset_css", StrictBool(true))?.0;

        Ok(App {
            id,
            name,
            style,
            reset_css,
        })
    }
}

/// Derive a valid D-Bus application ID (`io.github.waypane.<stem>`) from a config file path.
fn derive_app_id(config_path: Option<&Path>) -> String {
    let mut stem: String = config_path
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "waypane".into())
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();

    if stem.is_empty() || stem.starts_with(|c: char| c.is_ascii_digit()) {
        stem.insert(0, '_');
    }

    format!("io.github.waypane.{stem}")
}
