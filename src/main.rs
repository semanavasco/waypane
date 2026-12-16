use clap::Parser;
use gtk4::glib::ExitCode;

use waypane::{cli, sys};

fn main() -> ExitCode {
    sys::init_locale();

    let args = cli::Args::parse();

    match args.command {
        cli::Command::Run(config) => {
            config.init_logs();

            if !config.valid_path() {
                tracing::error!("Invalid configuration path: {}", config.path.display());
                return ExitCode::FAILURE;
            }

            if config.watch.is_some() {
                tracing::warn!("--watch is not implemented yet");
            }

            if config.inspect {
                tracing::warn!("--inspect is not implemented yet");
            }

            ExitCode::SUCCESS
        }
        cli::Command::Check { path } => {
            if !path.is_file() {
                eprintln!("Invalid configuration path: {}", path.display());
                return ExitCode::FAILURE;
            }

            eprintln!("Not implemented yet.");
            ExitCode::FAILURE
        }
        cli::Command::Stubs { output: _ } => {
            eprintln!("Not implemented yet.");
            ExitCode::FAILURE
        }
    }
}
