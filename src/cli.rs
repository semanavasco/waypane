//! Command line interface declaration and utilities for waypane.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// A wayland toolkit for building custom widgets using Lua
#[derive(Debug, Parser)]
#[command(version)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand, PartialEq)]
pub enum Command {
    /// Run waypane with the specified shell configuration
    Run(RunConfig),

    /// Check a Lua configuration file for errors and warnings.
    Check {
        /// Path to the shell configuration file.
        path: PathBuf,
    },

    /// Prints the stubs.lua file to stdout.
    Stubs {
        /// Optional path to write the stubs.lua into a file instead of stdout.
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    //
    // TODO: Add missing subcommands :
    // - waypane init (writes .luarc.json & stubs.lua onto cwd, behaves like git init (the cwd must
    // be empty))
    // - waypane luarc (prints the .luarc.json file to stdout)
    // - waypane emit +args (emits signals to a running waypane instance)
    // ...
}

#[derive(Debug, Parser, PartialEq)]
pub struct RunConfig {
    /// Path to the shell configuration file
    pub path: PathBuf,

    /// Set the log level (e.g., "info", "debug", "error")
    #[arg(short, long, default_value = "info")]
    pub log_level: tracing::Level,

    /// Whether to watch files for changes and reload automatically.
    #[arg(
        short,
        long,
        value_enum,
        num_args = 0..=1,
        default_missing_value = "all",
        require_equals = true
    )]
    pub watch: Option<WatchMode>,

    /// Open the GTK Inspector for live CSS and widget debugging.
    #[arg(long)]
    pub inspect: bool,
}

impl RunConfig {
    /// Initialize logging. `RUST_LOG` takes precedence, `--log-level` is the fallback when it is
    /// unset or empty.
    pub fn init_logs(&self) {
        let filter = tracing_subscriber::EnvFilter::builder()
            .with_default_directive(self.log_level.into())
            .from_env_lossy();

        tracing_subscriber::fmt().with_env_filter(filter).init();
    }

    /// Check if the provided path is a valid file path.
    pub fn valid_path(&self) -> bool {
        self.path.is_file()
    }
}

#[derive(Debug, Clone, ValueEnum, PartialEq, Eq)]
pub enum WatchMode {
    Lua,
    Css,
    All,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_defaults() {
        let args = Args::try_parse_from(["waypane", "run", "init.lua"]).unwrap();
        assert_eq!(
            args.command,
            Command::Run(RunConfig {
                path: PathBuf::from("init.lua"),
                log_level: tracing::Level::INFO,
                watch: None,
                inspect: false,
            })
        );
    }

    #[test]
    fn run_watch_missing_value_defaults_to_all() {
        let args =
            Args::try_parse_from(["waypane", "run", "-l", "debug", "--watch", "init.lua"]).unwrap();
        assert_eq!(
            args.command,
            Command::Run(RunConfig {
                path: PathBuf::from("init.lua"),
                log_level: tracing::Level::DEBUG,
                watch: Some(WatchMode::All),
                inspect: false,
            })
        );
    }

    #[test]
    fn run_watch_explicit_mode_and_inspect() {
        let args = Args::try_parse_from(["waypane", "run", "--watch=css", "--inspect", "bar.lua"])
            .unwrap();
        assert_eq!(
            args.command,
            Command::Run(RunConfig {
                path: PathBuf::from("bar.lua"),
                log_level: tracing::Level::INFO,
                watch: Some(WatchMode::Css),
                inspect: true,
            })
        );
    }

    #[test]
    fn run_watch_invalid_mode_errors() {
        let res = Args::try_parse_from(["waypane", "run", "--watch=toml", "init.lua"]);
        assert!(res.is_err());
    }

    #[test]
    fn check_subcommand() {
        let args = Args::try_parse_from(["waypane", "check", "bar.lua"]).unwrap();
        assert_eq!(
            args.command,
            Command::Check {
                path: PathBuf::from("bar.lua"),
            }
        );
    }

    #[test]
    fn stubs_stdout_and_output_file() {
        let stdout = Args::try_parse_from(["waypane", "stubs"]).unwrap();
        assert_eq!(stdout.command, Command::Stubs { output: None });

        let file = Args::try_parse_from(["waypane", "stubs", "-o", "stubs.lua"]).unwrap();
        assert_eq!(
            file.command,
            Command::Stubs {
                output: Some(PathBuf::from("stubs.lua")),
            }
        );
    }
}
