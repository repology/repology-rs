// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(test)]
#[coverage(off)]
mod tests;

use std::borrow::Cow;
use std::path::Path;
use std::time::Duration;

use anyhow::anyhow;
use serde::Deserialize;
use tracing::{error, info};

use crate::fetching::fetcher::{FetchStatus, Fetcher};
use crate::fetching::http::Http;
use crate::fetching::utils::compression::Compression;
use crate::fetching::utils::io::save_http_stream_to_file;
use crate::fetching::utils::metadata::FetchMetadata;
use crate::utils::transact_dir;

#[allow(dead_code, reason = "not all data fields must be used")]
mod data {
    use anyhow::bail;
    use serde::Deserialize;

    #[derive(Deserialize, Debug)]
    pub struct Checksum {
        #[serde(rename = "@type")]
        pub r#type: String,
        #[serde(rename = "#text")]
        pub value: String,
    }

    #[derive(Deserialize, Debug)]
    pub struct Location {
        #[serde(rename = "@href")]
        pub href: String,
    }

    #[derive(Deserialize, Debug)]
    pub struct Data {
        #[serde(rename = "@type")]
        pub r#type: String,
        pub checksum: Checksum,
        #[serde(rename = "open-checksum")]
        pub open_checksum: Option<Checksum>,
        pub location: Location,
        #[cfg(feature = "strict-parsers")]
        pub timestamp: u64, // XXX: float in centos 6
        pub size: u64,
        #[serde(rename = "open-size")]
        pub open_size: Option<u64>,
    }

    impl Data {
        pub fn checksum(&self) -> Option<&str> {
            self.open_checksum
                .as_ref()
                .map(|checksum| checksum.value.as_str())
        }
    }

    #[derive(Deserialize, Debug)]
    pub struct RepoMd {
        pub revision: u64,
        #[serde(rename = "data")]
        pub datas: Vec<Data>,
    }

    impl RepoMd {
        pub fn into_data_by_type(self, r#type: &str) -> anyhow::Result<Data> {
            for data in self.datas {
                if data.r#type == r#type {
                    return Ok(data);
                }
            }
            bail!(
                "cannot find required <data> entry of type \"{}\" in repomd.xml",
                r#type
            );
        }
    }
}

const STATE_FILE_NAME: &str = "state";
const METADATA_FILE_NAME: &str = "metadata.json";

#[derive(Deserialize)]
#[serde(default)]
pub struct RepodataFetcherOptions {
    pub url: String,
    pub timeout: Duration,
    pub data_type: String,
}

impl Default for RepodataFetcherOptions {
    fn default() -> Self {
        Self {
            url: String::new(),
            timeout: Duration::from_mins(1),
            data_type: "primary".to_string(),
        }
    }
}

pub struct RepodataFetcher {
    options: RepodataFetcherOptions,
}

impl RepodataFetcher {
    pub fn new(options: RepodataFetcherOptions) -> Self {
        Self { options }
    }
}

#[async_trait::async_trait]
impl Fetcher for RepodataFetcher {
    #[tracing::instrument(name = "RepodataFetcher", skip_all, fields(url = ?self.options.url))]
    async fn fetch(&self, path: &Path, http: &Http) -> anyhow::Result<FetchStatus> {
        let dir = transact_dir::TransactionalDir::new(path);
        dir.cleanup()?;

        let current_state = dir.current_state();

        let base_url = if self.options.url.ends_with("mirror.list") {
            // XXX: could use `super let` here, and then borrow, but this breaks syn → async_trait
            // See https://github.com/dtolnay/syn/issues/1889
            let urls: String = http
                .start_request()
                .with_timeout(self.options.timeout)
                .fetch_text(&self.options.url)
                .await?;
            let url = urls
                .split(|c: char| c.is_ascii_whitespace())
                .next()
                .expect("split should return non-empty iterator")
                .trim();
            info!(url, "got base url from mirrors list");
            Cow::from(url.to_string())
        } else if self.options.url.ends_with("/") {
            Cow::from(&self.options.url)
        } else {
            Cow::from(format!("{}/", self.options.url))
        };

        let repomd_data = http
            .start_request()
            .with_timeout(self.options.timeout)
            .fetch_xml::<data::RepoMd>(&format!("{}repodata/repomd.xml", base_url))
            .await?
            .into_data_by_type(&self.options.data_type)?;

        let repomd_data_checksum = repomd_data.checksum().ok_or_else(|| {
            anyhow!(
                "<open-checksum> is missing in repomd.xml entry with type {}",
                self.options.data_type
            )
        })?;

        if let Some(current_state) = current_state {
            let current_metadata_path = current_state.path.join(METADATA_FILE_NAME);
            let metadata_checksum = FetchMetadata::read(&current_metadata_path)
                .inspect_err(|err| {
                    error!(?err, path = ?current_metadata_path, "cannot read fetch metadata");
                })
                .unwrap_or_default()
                .checksum;

            info!(checksum = metadata_checksum, "got checksum");

            if metadata_checksum
                .is_some_and(|metadata_checksum| metadata_checksum == repomd_data_checksum)
            {
                info!("checksum has not changed, repository was not modified");
                return Ok(FetchStatus {
                    was_modified: false,
                    state_path: current_state.path.join(STATE_FILE_NAME),
                    acceptor: Box::new(|| {
                        Box::pin(async move {
                            let _ = current_state;
                            Ok(())
                        })
                    }),
                });
            }
        }

        let new_metadata = FetchMetadata {
            checksum: Some(repomd_data_checksum.into()),
            ..Default::default()
        };

        let next_state = dir.begin_replace()?;
        let next_state_path = next_state.path.join(STATE_FILE_NAME);

        let primary_url = format!("{}{}", base_url, repomd_data.location.href);

        let _permit = http.acquire(&primary_url).await;
        let response = http
            .create_client()?
            .get(&primary_url)
            .timeout(self.options.timeout)
            .send()
            .await?
            .error_for_status()?;

        save_http_stream_to_file(
            response,
            &next_state_path,
            Compression::from_extension(&primary_url, ".xml")?,
        )
        .await?;

        new_metadata.write(&next_state.path.join(METADATA_FILE_NAME))?;

        Ok(FetchStatus {
            was_modified: true,
            state_path: next_state_path,
            acceptor: Box::new(|| {
                Box::pin(async move {
                    next_state.commit()?;
                    Ok(())
                })
            }),
        })
    }

    async fn current_state(&self, path: &Path) -> anyhow::Result<Option<FetchStatus>> {
        Ok(transact_dir::TransactionalDir::new(path)
            .current_state()
            .map(|handle| FetchStatus {
                was_modified: false,
                state_path: handle.path.join(STATE_FILE_NAME),
                acceptor: Box::new(|| Box::pin(async { Ok(()) })),
            }))
    }
}
