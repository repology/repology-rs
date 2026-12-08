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
#![allow(
    dead_code,
    reason = "contains code for future use by things not yet moved from python implementation"
)]

mod commands;
mod fetching;
mod package;
mod parsing;
mod repositories;
mod ruleset;
mod storage;
mod utils;

use clap::Parser;
use tracing::warn;

use commands::Commands;

#[derive(Parser)]
#[command(version, about, long_about = None)]
pub struct CliArgs {
    /// Enable debug logging
    #[arg(long)]
    pub debug: bool,

    #[command(subcommand)]
    pub command: Commands,
}

fn init_logging(debug: bool) {
    use tracing_subscriber::filter::EnvFilter;
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;

    let layer = {
        let utc_offset = time::UtcOffset::current_local_offset().unwrap_or_else(|err| {
            warn!(?err, "cannot determine local UTC offset");
            time::UtcOffset::UTC
        });

        let time_format = time::macros::format_description!(
            "[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:6]"
        );

        tracing_subscriber::fmt::Layer::new()
            .with_target(false)
            .with_timer(tracing_subscriber::fmt::time::OffsetTime::new(
                utc_offset,
                time_format,
            ))
    };

    tracing_subscriber::registry()
        .with(EnvFilter::new(if debug { "debug" } else { "info" }))
        .with(layer)
        .init();
}

fn main() {
    let args = CliArgs::parse();

    init_logging(args.debug);

    args.command.run();
}
