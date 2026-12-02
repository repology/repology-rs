// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::time::Instant;

use crate::fetching::fetchers::create_fetcher_options_yaml;
use crate::fetching::http::Http;

/// One-shot fetcher run
#[derive(clap::Args)]
pub struct FetchCommand {
    /// Fetcher name
    #[arg(long = "fetcher", value_name = "PARSER")]
    fetcher_name: String,

    /// Fetcher options as YAML
    #[arg(long, value_name = "YAML")]
    fetcher_options: String,

    /// State path
    #[arg(long, value_name = "PATH")]
    state_path: PathBuf,
}

impl FetchCommand {
    pub async fn run(&self) {
        let fetcher =
            create_fetcher_options_yaml(&self.fetcher_name, &self.fetcher_options).unwrap();
        let start = Instant::now();

        let fetch_result = fetcher
            .fetch(&self.state_path, &Http::default())
            .await
            .unwrap();
        fetch_result.accept().await.unwrap();

        let duration = Instant::now() - start;
        eprintln!("Fetched in {:.2} sec", duration.as_secs_f64());
    }
}
