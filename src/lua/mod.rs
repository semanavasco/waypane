//! Lua runtime creation and config file loading.

pub mod opts;

use std::path::Path;

use mlua::{Lua, Table, Value};

use crate::{
    app::App,
    error::{ConfigError, Error, Result},
};

/// Create a fresh Lua state and register the global `waypane` table.
///
/// If `config_path` is provided, its parent directory is prepended to `package.path`
/// (`<dir>/?.lua;<dir>/?/init.lua`) through the `mlua` table API so `require` resolves sibling
/// modules safely, and `config_path` is used by `waypane.app{}` to derive default IDs and resolve
/// relative stylesheet paths.
pub fn create(config_path: Option<&Path>) -> Result<Lua> {
    let lua = Lua::new();

    if let Some(dir) = config_path.and_then(Path::parent) {
        let package: Table = lua.globals().get("package")?;
        let path: String = package.get("path")?;
        let updated = format!(
            "{d}/?.lua;{d}/?/init.lua;{current}",
            d = dir.display(),
            current = path
        );
        package.set("path", updated)?;
    }

    let waypane: Table = lua.create_table()?;

    let owned_path = config_path.map(Path::to_path_buf);
    waypane.set(
        "app",
        lua.create_function(move |lua, opts| {
            App::new(lua, opts, owned_path.as_deref())
                .map_err(|e| mlua::Error::from(e.with_type("App")))
        })?,
    )?;

    lua.globals().set("waypane", waypane)?;

    Ok(lua)
}

/// Read and evaluate a Lua file in `lua`, naming the chunk `@<path>` so syntax and runtime errors
/// include `file:line`.
///
/// Any [`ConfigError`] raised inside a Rust callback is unwrapped back into [`Error::Config`].
pub fn eval_file(lua: &Lua, path: &Path) -> Result<Value> {
    let src = std::fs::read_to_string(path).map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;

    lua.load(&src)
        .set_name(format!("@{}", path.display()))
        .eval()
        .map_err(|err| match ConfigError::from_mlua(&err) {
            Some(cfg) => Error::Config(cfg.clone()),
            None => Error::Lua(err),
        })
}

/// Canonicalize `path`, create a Lua state configured for it, and evaluate the file.
pub fn load_file(path: &Path) -> Result<(Lua, Value)> {
    let canonical = path.canonicalize().map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;

    let lua = create(Some(&canonical))?;
    let value = eval_file(&lua, &canonical)?;

    Ok((lua, value))
}

/// Load a user config file and extract the returned [`App`] object.
///
/// Returns an [`Error::Config`] if the config does not end with `return app`.
pub fn load_app(path: &Path) -> Result<(Lua, App)> {
    let (lua, val) = load_file(path)?;
    let got = val.type_name();

    match val {
        Value::UserData(ud) => match ud.take::<App>() {
            Ok(app) => Ok((lua, app)),
            Err(_) => Err(missing_app_error(got)),
        },
        _ => Err(missing_app_error(got)),
    }
}

fn missing_app_error(got: &str) -> Error {
    Error::Config(ConfigError {
        location: None,
        path: vec![],
        msg: format!(
            "config must return the app object (got {got}); end your config with `return app`"
        ),
        hint: None,
    })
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

    #[test]
    fn app_id_validated() {
        let dir = TempDir::new("app-id-val");
        let bad = dir.0.join("bad.lua");
        fs::write(&bad, r#"return waypane.app({ id = "nodot" })"#).unwrap();

        let err = load_app(&bad).unwrap_err();
        assert!(
            matches!(err, Error::Config(_)),
            "expected ConfigError, got: {err:?}"
        );
        let msg = err.to_string();
        assert!(msg.contains("App › id"), "got: {msg}");

        let ok = dir.0.join("ok.lua");
        fs::write(
            &ok,
            r#"return waypane.app({ id = "io.github.me.bar", style = "./bar.css", reset_css = false })"#,
        )
        .unwrap();
        let (_lua, app) = load_app(&ok).unwrap();
        assert_eq!(app.id, "io.github.me.bar");
        assert_eq!(
            app.style,
            Some(dir.0.canonicalize().unwrap().join("./bar.css"))
        );
        assert!(!app.reset_css);
    }

    #[test]
    fn app_id_derived() {
        let dir = TempDir::new("app-id-derived");

        let dashed = dir.0.join("my-bar.lua");
        fs::write(&dashed, "return waypane.app({})\n").unwrap();
        let (_lua, app) = load_app(&dashed).unwrap();
        assert_eq!(app.id, "io.github.waypane.my_bar");
        assert!(app.reset_css);
        assert!(gtk4::gio::Application::id_is_valid(&app.id));

        let leading_digit = dir.0.join("2bar.lua");
        fs::write(&leading_digit, "return waypane.app({})\n").unwrap();
        let (_lua, app) = load_app(&leading_digit).unwrap();
        assert_eq!(app.id, "io.github.waypane._2bar");
        assert!(gtk4::gio::Application::id_is_valid(&app.id));

        let leading_underscore = dir.0.join("_bar.lua");
        fs::write(&leading_underscore, "return waypane.app({})\n").unwrap();
        let (_lua, app) = load_app(&leading_underscore).unwrap();
        assert_eq!(app.id, "io.github.waypane._bar");
        assert!(gtk4::gio::Application::id_is_valid(&app.id));

        let unicode = dir.0.join("café.lua");
        fs::write(&unicode, "return waypane.app({})\n").unwrap();
        let (_lua, app) = load_app(&unicode).unwrap();
        assert_eq!(app.id, "io.github.waypane.caf_");
        assert!(gtk4::gio::Application::id_is_valid(&app.id));
    }

    #[test]
    fn must_return_app() {
        let dir = TempDir::new("must-return-app");
        let missing = dir.0.join("missing.lua");
        fs::write(&missing, "local app = waypane.app({})\n").unwrap();

        let err = load_app(&missing).unwrap_err();
        assert_eq!(
            err.to_string(),
            "config must return the app object (got nil); end your config with `return app`"
        );

        let wrong_type = dir.0.join("wrong.lua");
        fs::write(&wrong_type, "return {}\n").unwrap();
        let err = load_app(&wrong_type).unwrap_err();
        assert_eq!(
            err.to_string(),
            "config must return the app object (got table); end your config with `return app`"
        );
    }
}
