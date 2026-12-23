//! `manifold`: the application shell.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod a11y;
mod app;
mod batch;
mod branding;
mod cli;
mod commands;
mod defaults;
mod diag;
mod doc;
mod files;
mod icons;
mod input;
mod knowledge;
mod layout;
mod panel;
mod perf;
mod pick;
mod platform;
mod prefs;
mod script;
mod shot;
mod sketcher;
mod state;
mod strings;
mod strings_part;
#[cfg(test)]
mod test_dir;
mod theme;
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
    if options.batch {
        return batch::run(&options);
    }
    match app::run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("manifold: {err}");
            ExitCode::FAILURE
        }
    }
}
