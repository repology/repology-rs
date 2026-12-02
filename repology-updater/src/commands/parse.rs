// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::time::Instant;

use crate::parsing::parsers::create_parser_options_yaml;

/// One-shot parser run
#[derive(clap::Args)]
pub struct ParseCommand {
    /// Parser name
    #[arg(long = "parser", value_name = "PARSER")]
    parser_name: String,

    /// Parser options as YAML
    #[arg(long, value_name = "YAML")]
    parser_options: Option<String>,

    /// State path
    #[arg(long, value_name = "PATH")]
    state_path: PathBuf,

    /// Print parsed packages to stdout
    #[arg(long)]
    print: bool,
}

impl ParseCommand {
    pub fn run(&self) {
        let mut num_packages: u64 = 0;
        let parser = create_parser_options_yaml(
            &self.parser_name,
            self.parser_options.as_deref().unwrap_or_default(),
        )
        .unwrap();
        let start = Instant::now();
        parser
            .parse(&self.state_path, &mut |package_maker| {
                num_packages += 1;
                if self.print {
                    println!("{:#?}", package_maker.finalize()?)
                }
                Ok(())
            })
            .unwrap();
        let duration = Instant::now() - start;
        eprintln!(
            "Parsed {} package(s) in {:.2} sec ({:.2} packages/sec)",
            num_packages,
            duration.as_secs_f64(),
            num_packages as f64 / duration.as_secs_f64()
        );
    }
}
