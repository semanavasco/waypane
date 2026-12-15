//! Command line interface declaration and utilities for waypane.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// A wayland toolkit for building custom widgets using Lua
#[derive(Debug, Parser)]
#[clap(version)]
pub struct Args {
    #[clap(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand, PartialEq)]
pub enum Command {
    /// Run waypane with the specified shell configuration
    Run(RunConfig),
    //
    // TODO: Add missing subcommands :
    // - waypane init (writes .luarc.json & stubs.lua onto cwd, behaves like git init (the cwd must
    // be empty))
    // - waypane stubs (prints the stubs.lua file to stdout)
    // - waypane luarc (prints the .luarc.json file to stdout)
    // - waypane check <path> (evaluates + validates the lua configuration file)
    // - waypane emit +args (emits signals to a running waypane instance)
    // ...
}

#[derive(Debug, Parser, PartialEq)]
pub struct RunConfig {
    /// Path to the shell configuration file
    pub path: PathBuf,

    /// Set the log level (e.g., "info", "debug", "error")
    #[clap(short, long, default_value = "info")]
    pub log_level: tracing::Level,
    //
    // TODO: Add more options for the run command, such as:
    // - --watch[=lua|css|all] (watch for changes in the specified file types)
    // ...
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
