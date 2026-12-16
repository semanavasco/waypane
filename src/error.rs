//! Error handling utilities for waypane.

use std::fmt::{Display, Write};
use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A problem with the user's config: a missing field, a wrong type, an unknown key, etc.
    #[error(transparent)]
    Config(#[from] ConfigError),

    /// Filesystem I/O error, carrying the path that failed.
    #[error("io error on {path}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// A Glib/GTK error, carrying the underlying Glib error.
    #[error(transparent)]
    Glib(#[from] gtk4::glib::Error),

    /// A Lua error, carrying the underlying Lua error.
    #[error(transparent)]
    Lua(#[from] mlua::Error),
}

impl Error {
    /// Prepend a [`Segment::Type`] to the field path when this error is an [`Error::Config`].
    ///
    /// Non-config errors are returned unchanged.
    pub fn with_type(mut self, ty: impl Into<String>) -> Self {
        if let Error::Config(ref mut cfg) = self {
            cfg.path.insert(0, Segment::Type(ty.into()));
        }
        self
    }
}

impl From<Error> for mlua::Error {
    fn from(value: Error) -> Self {
        match value {
            Error::Lua(e) => e,
            other => mlua::Error::external(other),
        }
    }
}

/// A problem with the user's config: a missing field, a wrong type, an unknown key, etc.
#[derive(Debug, Clone, thiserror::Error)]
pub struct ConfigError {
    /// The location in the config file where the error occurred, if known.
    pub location: Option<Location>,
    /// The path to the field in the config file where the error occurred, if known.
    pub path: Vec<Segment>,
    /// The error message.
    pub msg: String,
    /// A hint for the user on how to fix the error, if known.
    pub hint: Option<String>,
}

impl ConfigError {
    /// Extract a nested [`ConfigError`] carried inside an [`mlua::Error`] (through
    /// `ExternalError`, `CallbackError`, `BadArgument`, or `WithContext`).
    pub fn from_mlua(err: &mlua::Error) -> Option<&Self> {
        err.downcast_ref::<Self>()
            .or_else(|| match err.downcast_ref::<Error>() {
                Some(Error::Config(cfg)) => Some(cfg),
                _ => None,
            })
    }
}

impl Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(loc) = &self.location {
            write!(f, "{}:{}: ", loc.file, loc.line)?;
        }

        if !self.path.is_empty() {
            for (i, seg) in self.path.iter().enumerate() {
                match seg {
                    Segment::Index(idx) => write!(f, "[{idx}]")?,
                    Segment::Type(s) | Segment::Field(s) => {
                        if i > 0 {
                            write!(f, " › ")?;
                        }
                        write!(f, "{s}")?;
                    }
                }
            }

            write!(f, ": ")?;
        }

        write!(f, "{}", self.msg)?;

        if let Some(hint) = &self.hint {
            write!(f, " ({hint})")?;
        }

        Ok(())
    }
}

/// A location in a config file, used for error reporting.
#[derive(Debug, Clone)]
pub struct Location {
    pub file: String,
    pub line: u32,
}

/// A segment in a config path, used for error reporting.
#[derive(Debug, Clone)]
pub enum Segment {
    /// A type name, e.g., "Label" or "Button".
    Type(String),
    /// A field name, e.g., "text" or "on_click".
    Field(String),
    /// An index in an array, which attaches to the previous segment, e.g., `children[3]`.
    Index(usize),
}

/// Render an error with its full `source` chain, one `caused by:` line per level.
/// Used by anything that logs rather than propagates.
pub fn report(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut src = err.source();

    while let Some(e) = src {
        let _ = write!(out, "\n  caused by: {e}");
        src = e.source();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_label_unknown_field_with_hint() {
        let err = ConfigError {
            location: Some(Location {
                file: "bar.lua".into(),
                line: 42,
            }),
            path: vec![Segment::Type("Label".into())],
            msg: "unknown field 'txt'".into(),
            hint: Some("did you mean 'text'?".into()),
        };

        assert_eq!(
            err.to_string(),
            "bar.lua:42: Label: unknown field 'txt' (did you mean 'text'?)"
        );
    }

    #[test]
    fn display_nested_pane_field() {
        let err = ConfigError {
            location: Some(Location {
                file: "bar.lua".into(),
                line: 57,
            }),
            path: vec![
                Segment::Type("pane \"bar\"".into()),
                Segment::Field("anchors".into()),
                Segment::Field("tpo".into()),
            ],
            msg: "unknown field".into(),
            hint: None,
        };

        assert_eq!(
            err.to_string(),
            "bar.lua:57: pane \"bar\" › anchors › tpo: unknown field"
        );
    }

    #[test]
    fn display_container_indexed_child() {
        let err = ConfigError {
            location: Some(Location {
                file: "bar.lua".into(),
                line: 60,
            }),
            path: vec![
                Segment::Type("Container".into()),
                Segment::Field("children".into()),
                Segment::Index(3),
            ],
            msg: "expected a widget, got table".into(),
            hint: None,
        };

        assert_eq!(
            err.to_string(),
            "bar.lua:60: Container › children[3]: expected a widget, got table"
        );
    }

    #[test]
    fn display_without_location_or_path() {
        let bare = ConfigError {
            location: None,
            path: vec![],
            msg: "config must return the app object".into(),
            hint: None,
        };
        assert_eq!(bare.to_string(), "config must return the app object");

        let field_only = ConfigError {
            location: None,
            path: vec![Segment::Field("tpo".into())],
            msg: "unknown field".into(),
            hint: Some("did you mean 'top'?".into()),
        };
        assert_eq!(
            field_only.to_string(),
            "tpo: unknown field (did you mean 'top'?)"
        );
    }

    #[test]
    fn display_report_caused_by_chain() {
        let io_err = Error::Io {
            path: PathBuf::from("/tmp/missing.lua"),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "file not found"),
        };
        assert_eq!(
            report(&io_err),
            "io error on /tmp/missing.lua\n  caused by: file not found"
        );

        let cfg_err: Error = ConfigError {
            location: Some(Location {
                file: "bar.lua".into(),
                line: 10,
            }),
            path: vec![Segment::Type("Label".into())],
            msg: "missing required field 'text'".into(),
            hint: None,
        }
        .into();
        assert_eq!(
            report(&cfg_err),
            "bar.lua:10: Label: missing required field 'text'"
        );
    }
}
