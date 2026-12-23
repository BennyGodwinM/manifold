//! `manifold`: the application shell.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod app;
mod branding;
mod cli;
mod commands;
mod defaults;
mod diag;
mod files;
mod icons;
mod input;
mod layout;
mod platform;
mod prefs;
mod shot;
mod state;
mod strings;
#[cfg(test)]
mod test_dir;
mod theme;
mod tree_model;
mod viewport;

use std::process::ExitCode;

fn main() -> ExitCode {
    let options = match cli::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(err) => {
            eprintln!("manifold: {err}\n\n{}", cli::HELP);
            return ExitCode::from(2);
        }
    };
    if options.help {
        strings::register_all();
        println!("{}", strings::tr("cli.help"));
        return ExitCode::SUCCESS;
    }
    match app::run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("manifold: {err}");
            ExitCode::FAILURE
        }
    }
}
