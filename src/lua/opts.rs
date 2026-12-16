//! Strict option-table parsing helpers for Lua configuration tables.

use mlua::{FromLua, Lua, Value};

use crate::error::{ConfigError, Error, Result, Segment};

/// A wrapper type that accepts only Lua booleans (`true`/`false`), rejecting truthy coercions
/// such as `"false"` or `0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrictBool(pub bool);

impl FromLua for StrictBool {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        match value {
            Value::Boolean(b) => Ok(StrictBool(b)),
            _ => Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "bool".to_string(),
                message: Some("expected a boolean value".to_string()),
            }),
        }
    }
}

/// A wrapper type that accepts Lua integers or exact whole-number floats (such as `16 / 2`),
/// rejecting fractional floats, out-of-range values, and numeric strings like `"8"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrictInt<T>(pub T);

impl<T: TryFrom<i64>> FromLua for StrictInt<T> {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        match value {
            Value::Integer(i) => match T::try_from(i) {
                Ok(v) => Ok(StrictInt(v)),
                Err(_) => Err(mlua::Error::FromLuaConversionError {
                    from: value.type_name(),
                    to: std::any::type_name::<T>().to_string(),
                    message: Some("integer out of range".to_string()),
                }),
            },
            Value::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && n >= i64::MIN as f64
                    && n < i64::MAX as f64 =>
            {
                match T::try_from(n as i64) {
                    Ok(v) => Ok(StrictInt(v)),
                    Err(_) => Err(mlua::Error::FromLuaConversionError {
                        from: value.type_name(),
                        to: std::any::type_name::<T>().to_string(),
                        message: Some("integer out of range".to_string()),
                    }),
                }
            }
            _ => Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: std::any::type_name::<T>().to_string(),
                message: Some("expected an integer value".to_string()),
            }),
        }
    }
}

/// Extension methods for reading typed fields from Lua option tables with structured
/// [`ConfigError`] field paths.
pub trait TableExt {
    /// Read a required field from the table, returning a [`ConfigError`] naming `key` if absent or
    /// `nil`.
    fn req<T: FromLua>(&self, lua: &Lua, key: &str) -> Result<T>;

    /// Read an optional field from the table, returning `default` if absent or `nil`.
    fn opt<T: FromLua>(&self, lua: &Lua, key: &str, default: T) -> Result<T>;

    /// Read an optional field from the table, returning `None` if absent or `nil`.
    ///
    /// Type conversion failures are wrapped in a [`ConfigError`] with `key` as the field segment,
    /// and nested [`ConfigError`]s returned from inner `FromLua` impls have `key` prepended to
    /// their path.
    fn maybe<T: FromLua>(&self, lua: &Lua, key: &str) -> Result<Option<T>>;
}

impl TableExt for mlua::Table {
    fn req<T: FromLua>(&self, lua: &Lua, key: &str) -> Result<T> {
        self.maybe(lua, key)?.ok_or_else(|| {
            ConfigError {
                location: None,
                path: vec![Segment::Field(key.into())],
                msg: "missing required field".into(),
                hint: None,
            }
            .into()
        })
    }

    fn opt<T: FromLua>(&self, lua: &Lua, key: &str, default: T) -> Result<T> {
        Ok(self.maybe(lua, key)?.unwrap_or(default))
    }

    fn maybe<T: FromLua>(&self, lua: &Lua, key: &str) -> Result<Option<T>> {
        let val: Value = self.get(key)?;

        if val.is_nil() {
            return Ok(None);
        }

        match T::from_lua(val, lua) {
            Ok(v) => Ok(Some(v)),
            Err(err) => match &err {
                mlua::Error::FromLuaConversionError { from, to, message } => {
                    Err(Error::Config(ConfigError {
                        location: None,
                        path: vec![Segment::Field(key.into())],
                        msg: match message {
                            Some(m) => format!("{m}, got {from}"),
                            None => format!("expected {to} but got {from}"),
                        },
                        hint: None,
                    }))
                }
                other
                    if let Some(cfg) =
                        other.downcast_ref::<ConfigError>().or_else(|| {
                            match other.downcast_ref::<Error>() {
                                Some(Error::Config(cfg)) => Some(cfg),
                                _ => None,
                            }
                        }) =>
                {
                    let mut cfg = cfg.clone();
                    cfg.path.insert(0, Segment::Field(key.into()));
                    Err(Error::Config(cfg))
                }
                _ => Err(Error::Lua(err)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use mlua::Table;

    use super::*;

    #[test]
    fn strict_bool() {
        let lua = Lua::new();
        let tbl: Table = lua
            .load(r#"return { ok_t = true, ok_f = false, bad_str = "false", bad_int = 0 }"#)
            .eval()
            .unwrap();

        assert_eq!(
            tbl.req::<StrictBool>(&lua, "ok_t").unwrap(),
            StrictBool(true)
        );
        assert_eq!(
            tbl.req::<StrictBool>(&lua, "ok_f").unwrap(),
            StrictBool(false)
        );

        let err_str = tbl.req::<StrictBool>(&lua, "bad_str").unwrap_err();
        assert_eq!(
            err_str.to_string(),
            "bad_str: expected a boolean value, got string"
        );

        let err_int = tbl.req::<StrictBool>(&lua, "bad_int").unwrap_err();
        assert_eq!(
            err_int.to_string(),
            "bad_int: expected a boolean value, got integer"
        );
    }

    #[test]
    fn integer_strict() {
        let lua = Lua::new();
        let tbl: Table = lua
            .load(
                r#"return {
                    exact = 8,
                    neg = -1,
                    div_exact = 16 / 2,
                    frac = 1.5,
                    str_num = "8",
                    huge = 10000000000,
                    inf = math.huge,
                }"#,
            )
            .eval()
            .unwrap();

        assert_eq!(
            tbl.req::<StrictInt<i32>>(&lua, "exact").unwrap(),
            StrictInt(8)
        );
        assert_eq!(
            tbl.req::<StrictInt<i32>>(&lua, "neg").unwrap(),
            StrictInt(-1)
        );
        assert_eq!(
            tbl.req::<StrictInt<i32>>(&lua, "div_exact").unwrap(),
            StrictInt(8)
        );

        assert!(tbl.req::<StrictInt<i32>>(&lua, "frac").is_err());
        assert!(tbl.req::<StrictInt<i32>>(&lua, "str_num").is_err());
        assert!(tbl.req::<StrictInt<i32>>(&lua, "inf").is_err());

        let out_of_range = tbl.req::<StrictInt<i32>>(&lua, "huge").unwrap_err();
        assert!(out_of_range.to_string().contains("out of range"));

        let neg_u32 = tbl.req::<StrictInt<u32>>(&lua, "neg").unwrap_err();
        assert!(neg_u32.to_string().contains("out of range"));
    }

    #[test]
    fn req_missing_names_field() {
        let lua = Lua::new();
        let tbl: Table = lua.load("return { explicit_nil = nil }").eval().unwrap();

        let err = tbl.req::<String>(&lua, "text").unwrap_err();
        assert_eq!(err.to_string(), "text: missing required field");

        let err_nil = tbl.req::<String>(&lua, "explicit_nil").unwrap_err();
        assert_eq!(err_nil.to_string(), "explicit_nil: missing required field");

        assert_eq!(tbl.opt::<i32>(&lua, "spacing", 8).unwrap(), 8);
        assert_eq!(tbl.maybe::<String>(&lua, "text").unwrap(), None);
    }

    #[test]
    fn nested_config_error_preserves_path() {
        #[derive(Debug)]
        struct Inner;
        impl FromLua for Inner {
            fn from_lua(_: Value, _: &Lua) -> mlua::Result<Self> {
                Err(Error::Config(ConfigError {
                    location: None,
                    path: vec![Segment::Field("tpo".into())],
                    msg: "unknown field".into(),
                    hint: Some("did you mean 'top'?".into()),
                })
                .into())
            }
        }

        let lua = Lua::new();
        let tbl: Table = lua
            .load("return { anchors = { tpo = true } }")
            .eval()
            .unwrap();
        let err = tbl.req::<Inner>(&lua, "anchors").unwrap_err();
        assert_eq!(
            err.to_string(),
            "anchors › tpo: unknown field (did you mean 'top'?)"
        );
    }
}
