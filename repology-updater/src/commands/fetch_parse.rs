// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::fetching::fetchers::create_fetcher_options_yaml;
use crate::fetching::http::Http;
use crate::parsing::parsers::create_parser_options_yaml;

/// Run both a fetcher and a parser
///
/// Freshly fetched state is only accepted if parsing succeeds
#[derive(clap::Args)]
pub struct FetchParseCommand {
    /// Fetcher name
    #[arg(long = "fetcher", value_name = "PARSER")]
    fetcher_name: String,

    /// Fetcher options as YAML
    #[arg(long, value_name = "YAML")]
    fetcher_options: String,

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

impl FetchParseCommand {
    pub async fn run(&self) {
        let parser = create_parser_options_yaml(
            &self.parser_name,
            self.parser_options.as_deref().unwrap_or_default(),
        )
        .unwrap();
        let fetcher =
            create_fetcher_options_yaml(&self.fetcher_name, &self.fetcher_options).unwrap();

        let start = Instant::now();
        let fetch_result = fetcher
            .fetch(&self.state_path, &Http::default())
            .await
            .unwrap();
        let duration = Instant::now() - start;

        eprintln!("Fetched in {:.2} sec", duration.as_secs_f64());

        let res: anyhow::Result<(u64, Duration)> = {
            let print = self.print;
            let path = fetch_result.state_path.clone();
            async_rayon::spawn(move || {
                let mut num_packages: u64 = 0;
                let start = Instant::now();
                parser.parse(&path, &mut |package_maker| {
                    num_packages += 1;
                    if print {
                        println!("{:#?}", package_maker.finalize()?)
                    }
                    Ok(())
                })?;
                let parse_duration = Instant::now() - start;
                Ok((num_packages, parse_duration))
            })
            .await
        };

        let (num_packages, parse_duration) = match res {
            Ok(res) => res,
            Err(e) => {
                eprintln!("Parsing failed ({:?}), rejecting freshly fetched data", e);
                return;
            }
        };

        fetch_result.accept().await.unwrap();

        eprintln!(
            "Parsed {} package(s) in {:.2} sec ({:.2} packages/sec)",
            num_packages,
            parse_duration.as_secs_f64(),
            num_packages as f64 / parse_duration.as_secs_f64()
        );
    }
}
