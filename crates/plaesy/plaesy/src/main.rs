use std::process::ExitCode;

use clap::Parser;
use plaesy::cli::{self, Cli};

fn main() -> ExitCode {
    cli::run_exit(Cli::parse())
}
