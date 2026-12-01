// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

#![feature(const_trait_impl)]
#![cfg_attr(test, feature(coverage_attribute))]
#![cfg_attr(test, feature(cow_is_borrowed))]
#![feature(default_field_values)]
#![feature(file_buffered)]
#![feature(iter_collect_into)]
#![feature(iter_intersperse)]
#![feature(iterator_try_collect)]
#![cfg_attr(test, feature(test))]
#![feature(trait_alias)]
#![feature(const_default)]
#![feature(try_blocks)]

mod config;
mod fetching;
mod package;
mod parsing;
mod raw_commands;
mod repositories;
mod ruleset;
mod storage;
mod utils;

use clap::Parser;

use config::{CliArgs, Commands};

fn main() {
    let args = CliArgs::parse();

    match &args.command {
        Commands::Raw { command } => {
            raw_commands::raw_command(command, &args);
        }
    }
}
