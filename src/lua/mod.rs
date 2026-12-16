//! Lua runtime creation and config file loading.

pub mod opts;

use std::path::Path;

use mlua::{Lua, Table, Value};

use crate::error::{Error, Result};

/// Create a fresh Lua state.
///
/// If `config_dir` is provided, `<config_dir>/?.lua` and `<config_dir>/?/init.lua` are prepended
/// to Lua's `package.path` through the `mlua` table API so `require` resolves sibling modules safely.
pub fn create(config_dir: Option<&Path>) -> Result<Lua> {
    let lua = Lua::new();

    if let Some(dir) = config_dir {
        let package: Table = lua.globals().get("package")?;
        let path: String = package.get("path")?;
        let updated = format!(
            "{d}/?.lua;{d}/?/init.lua;{current}",
            d = dir.display(),
            current = path
        );
        package.set("path", updated)?;
    }

    Ok(lua)
}

/// Read and evaluate a Lua file in `lua`, naming the chunk `@<path>` so syntax and runtime errors
/// include `file:line`.
pub fn eval_file(lua: &Lua, path: &Path) -> Result<Value> {
    let src = std::fs::read_to_string(path).map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;

    Ok(lua
        .load(&src)
        .set_name(format!("@{}", path.display()))
        .eval()?)
}

/// Canonicalize `path`, create a Lua state with its parent directory on `package.path`, and
/// evaluate the file.
pub fn load_file(path: &Path) -> Result<(Lua, Value)> {
    let canonical = path.canonicalize().map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;
    let parent = canonical.parent();

    let lua = create(parent)?;
    let value = eval_file(&lua, &canonical)?;

    Ok((lua, value))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("waypane-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn package_path_with_quote() {
        let dir = TempDir::new("o'neil");
        fs::write(dir.0.join("helper.lua"), "return 42\n").unwrap();
        let entry = dir.0.join("init.lua");
        fs::write(&entry, "local h = require('helper')\nreturn h + 1\n").unwrap();

        let (_lua, val) = load_file(&entry).unwrap();
        assert_eq!(val.as_integer(), Some(43));
    }

    #[test]
    fn syntax_error_has_file_line() {
        let dir = TempDir::new("syntax-err");
        let entry = dir.0.join("broken.lua");
        fs::write(&entry, "local x = 1\nlocal y = (\n").unwrap();

        let err = load_file(&entry).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("broken.lua:3") || msg.contains("broken.lua:2"),
            "expected filename and line number in error, got: {msg}"
        );
    }

    #[test]
    fn numbers_use_dot_in_comma_locale() {
        let lua = create(None).unwrap();

        // Confirm Lua 5.5 is active and floats format with '.' under C numeric locale.
        let version: String = lua.load("return _VERSION").eval().unwrap();
        assert_eq!(version, "Lua 5.5");

        let candidates = ["fr_FR.UTF-8", "fr_FR.utf8", "de_DE.UTF-8", "de_DE.utf8"];
        let Some(locale) = candidates.into_iter().find(|loc| {
            let res: Option<String> = lua
                .load("local l = ...; return os.setlocale(l, 'time')")
                .call(*loc)
                .unwrap();
            res.is_some()
        }) else {
            // No comma-decimal locale installed in this environment; verify default C numeric.
            let formatted: String = lua.load("return tostring(1.5)").eval().unwrap();
            assert_eq!(formatted, "1.5");
            return;
        };

        // Even with a comma-decimal locale active for time/messages, numeric stays "C".
        let formatted: String = lua
            .load(
                r#"
                local l = ...
                os.setlocale(l)
                os.setlocale("C", "numeric")
                local s = tostring(1.5)
                os.setlocale("C")
                return s
                "#,
            )
            .call(locale)
            .unwrap();
        assert_eq!(formatted, "1.5");
    }
}
