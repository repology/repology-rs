// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

mod file;
mod repodata;

use crate::fetching::fetcher::Fetcher;

pub fn create_fetcher_options_yaml(
    name: &str,
    options_yaml: &str,
) -> anyhow::Result<Box<dyn Fetcher>> {
    create_fetcher_options_json(
        name,
        if options_yaml.is_empty() {
            serde_json::Value::Object(Default::default())
        } else {
            serde_saphyr::from_str::<serde_json::Value>(options_yaml)?
        },
    )
}

pub fn create_fetcher_options_json(
    name: &str,
    options: serde_json::Value,
) -> anyhow::Result<Box<dyn Fetcher>> {
    match name {
        "FileFetcher" => {
            let options: file::FileFetcherOptions = serde_json::from_value(options)?;
            Ok(Box::new(file::FileFetcher::new(options)))
        }
        "RepodataFetcher" => {
            let options: repodata::RepodataFetcherOptions = serde_json::from_value(options)?;
            Ok(Box::new(repodata::RepodataFetcher::new(options)))
        }
        _ => Err(anyhow::anyhow!("invalid fetcher name {}", name)),
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    #[test]
    fn test_create() {
        assert!(
            create_fetcher_options_yaml(
                "FileFetcher",
                "{url: https://example.com/somedata, compression: gz}"
            )
            .is_ok()
        );
    }

    #[test]
    fn test_create_invalid() {
        assert!(
            create_fetcher_options_yaml(
                "NonexistentFetcher",
                "{url: https://example.com/somedata, compression: gz}"
            )
            .is_err()
        );
    }
}
