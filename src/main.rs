use clap::Parser;
use gtk4::glib::ExitCode;

use waypane::cli;

fn main() -> ExitCode {
    let args = cli::Args::parse();

    match args.command {
        cli::Command::Run(config) => {
            config.init_logs();

            if !config.valid_path() {
                tracing::error!("Invalid configuration path: {}", config.path.display());
                return ExitCode::FAILURE;
            }

            ExitCode::SUCCESS
        }
    }
}
