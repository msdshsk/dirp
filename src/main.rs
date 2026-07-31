mod actions;
mod bookmark_editor;
mod bookmarks;
mod cli;
mod help;
mod listing;
mod path_utils;
mod picker;
mod shell_integration;

use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;

use crate::cli::{Cli, Command};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dirp: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => listing::list(
            &cli.path,
            listing::ListOptions {
                hide_hidden: cli.hide,
                exact_time: cli.exact_time,
            },
        ),
        Some(Command::View(args)) => actions::view(args),
        Some(Command::Edit(args)) => actions::edit(args),
        Some(Command::Open(args)) => actions::open_path(args),
        Some(Command::Pick(args)) => actions::pick(args),
        Some(Command::Mark(args)) => bookmarks::run(args),
        Some(Command::Help(args)) => help::show(args),
        Some(Command::ShellInit(args)) => shell_integration::print(args.shell),
    }
}
