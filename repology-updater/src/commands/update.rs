// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::sync::Arc;

use async_rayon::AsyncThreadPool;
use tracing::{error, info, warn};

use crate::fetching::fetcher::FetchStatus;
use crate::fetching::http::Http;
use crate::parsing::error::PackageParsingError;
use crate::repositories::RepositoryRegistry;
use crate::storage::{Storage, normalize_path_component};
use crate::utils::transact_dir::TransactionalDir;

#[derive(Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
enum FetchMode {
    #[default]
    No,
    Once,
    Auto,
    Force,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
enum ParseMode {
    #[default]
    No,
    Once,
    Auto,
    Force,
}

/// Run complete update process
#[derive(clap::Args)]
pub struct UpdateCommand {
    /// Path to repositories config
    #[arg(long, value_name = "PATH")]
    repositories_path: PathBuf,

    /// Path to storage
    #[arg(long, value_name = "PATH")]
    storage_path: PathBuf,

    /// Whether do fetch repositories
    #[arg(long = "fetch", value_name = "MODE")]
    fetch_mode: FetchMode,

    /// Whether do parse repositories
    #[arg(long = "parse", value_name = "MODE")]
    parse_mode: ParseMode,

    /// Parallel parse jobs
    #[arg(long, value_name = "COUNT", default_value_t = 1)]
    parse_jobs: usize,

    /// Repository names/aliases to process
    #[arg(long, value_name = "NAME or GROUP")]
    repository: String,
}

impl UpdateCommand {
    pub async fn run(&self) {
        let repository_registry = RepositoryRegistry::parse(&self.repositories_path).unwrap();
        let storage = Arc::new(Storage::new(&self.storage_path));
        let http = Arc::new(Http::default());
        let parse_pool = Arc::new(
            rayon::ThreadPoolBuilder::new()
                .num_threads(self.parse_jobs)
                .build()
                .unwrap(),
        );

        let mut fetch_joinset = tokio::task::JoinSet::new();

        for repository_config in repository_registry.iter_by_alias(&self.repository) {
            let fetch_mode = self.fetch_mode;
            let parse_mode = self.parse_mode;
            let storage = Arc::clone(&storage);
            let http = Arc::clone(&http);
            let parse_pool = Arc::clone(&parse_pool);
            fetch_joinset.spawn(async move {
                    info!(repository = repository_config.name, "fetch job started");

                    let mut fetch_statuses: Vec<FetchStatus> = vec![];
                    // XXX: Each repository individual sources are fetched sequentially.
                    // At first glance, this doesn't matter as politeness won't allow to fetch
                    // them in parallel anyway. In reality, due to tokio mutex FIFO logic,
                    // this leads to very undesired effect of fetching first sources from all
                    // repos, then second sources from all repos and so on, extending each
                    // individual repository fetch period to almost overall update operation
                    // period. This can be fixed by feting each source concurrently.
                    for source_config in &repository_config.sources {
                        let fetch_path = storage.fetched_path(&repository_config.name, &source_config.name);
                        // Creating parent directory here, for fetcher to be aware when it's
                        // first time fetch; XXX: instead, transactfs should use its own
                        // subdirs
                        std::fs::create_dir_all(fetch_path.parent().unwrap()).unwrap();
                        let fetcher = &source_config
                            .fetcher;

                        if fetch_mode == FetchMode::No && let Some(status) = fetcher.current_state(&fetch_path).await.unwrap() {
                            info!(
                                repository = repository_config.name,
                                source = source_config.name,
                                "using existing source state in fetch=no mode"
                            );
                            fetch_statuses.push(status);
                        } else if fetch_mode == FetchMode::No {
                            warn!(
                                repository = repository_config.name,
                                source = source_config.name,
                                "no existing source state in fetch=no mode"
                            );
                        } else if fetch_mode == FetchMode::Once && let Some(status) = fetcher.current_state(&fetch_path).await.unwrap() {
                            info!(
                                repository = repository_config.name,
                                source = source_config.name,
                                "using existing source state in fetch=once mode"
                            );
                            fetch_statuses.push(status);
                        } else {
                            info!(
                                repository = repository_config.name,
                                source = source_config.name,
                                "fetch source start"
                            );
                            match fetcher.fetch(&fetch_path, &http).await {
                                Ok(status) => {
                                    info!(
                                        repository = repository_config.name,
                                        source = source_config.name,
                                        "fetch source success"
                                    );
                                    fetch_statuses.push(status);
                                }
                                Err(error) => {
                                    error!(
                                        repository = repository_config.name,
                                        source = source_config.name,
                                        ?error,
                                        "fetch source failed, not fetching any more sources for this repository"
                                    );
                                    break;
                                }
                            };
                        }
                    }

                    if fetch_statuses.len() != repository_config.sources.len() {
                        error!(
                            repository = repository_config.name,
                            "incomplete fetch, canceling the update"
                        );
                        return;
                    }

                    let has_modified_sources = fetch_statuses.iter().any(|status| status.was_modified);

                    let parsed_path = storage.parsed_path(&repository_config.name);
                    std::fs::create_dir_all(parsed_path.parent().unwrap()).unwrap();
                    let parsed_dir = TransactionalDir::new(parsed_path);

                    let mut do_unsafe_fetched_commit = false;

                    if parse_mode == ParseMode::No && parsed_dir.current_state().is_some() {
                        info!(
                            repository = repository_config.name,
                            "using existing parsed state in parse=no mode"
                        );
                        do_unsafe_fetched_commit = true;
                    } else if parse_mode == ParseMode::No {
                        warn!(
                            repository = repository_config.name,
                            "no existing parsed state in parse=no mode"
                        );
                        do_unsafe_fetched_commit = true;
                    } else if parse_mode == ParseMode::Once && parsed_dir.current_state().is_some() {
                        info!(
                            repository = repository_config.name,
                            "using existing parsed state in parse=once mode"
                        );
                        do_unsafe_fetched_commit = true;
                    } else if parse_mode == ParseMode::Auto && parsed_dir.current_state().is_some() && !has_modified_sources {
                        info!(
                            repository = repository_config.name,
                            "using existing parsed state in parse=auto mode with no fetched updates"
                        );
                    } else {
                        let parsed_tx = parsed_dir.begin_replace().unwrap();

                        info!(repository = repository_config.name, "running parse jobs");

                        for (source_config, fetch_status) in
                            repository_config.sources.iter().cloned().zip(fetch_statuses.iter())
                        {
                            let repository_config = Arc::clone(&repository_config);
                            let fetched_path = fetch_status.state_path.clone();
                            let parsed_path = parsed_tx.path.join(normalize_path_component(&source_config.name));
                            // Creating parent directory here, for fetcher to be aware when it's
                            // first time fetch; XXX: instead, transactfs should use its own
                            // subdirs
                            let parser = Arc::clone(&source_config.parser);
                            parse_pool.spawn_fifo_async(move || -> anyhow::Result<()> {
                                info!(
                                    repository = repository_config.name,
                                    parsed_path = parsed_path.display().to_string(),
                                    fetched_path = fetched_path.display().to_string(),
                                    "parse job started"
                                );
                                let file = std::fs::File::create(parsed_path).expect("state should exist");
                                parser.parse(&fetched_path, &mut |package_maker| {
                                    serde_json::to_writer(
                                        &file,
                                        &package_maker.finalize().map_err(|err| {
                                            PackageParsingError::Custom(format!(
                                                "failed to parse package ({err})"
                                            ))
                                        })?,
                                    )
                                    .map_err(|err| {
                                        PackageParsingError::Custom(format!(
                                            "failed to serialize parsed packege ({err})"
                                        ))
                                    })?;
                                    Ok(())
                                })?;
                                info!(repository = repository_config.name, "parse job succeeded");
                                Ok(())
                            }).await.unwrap();
                        }

                        // XXX: This operation is not atomic as we accept each source independently
                        // and each accept may fail (unlikely for FileFetcher and alike since
                        // that's only a directory move, but more likely for Git sources. We could
                        // consider accepting whole repository at once, that would be easy for
                        // FileFetcher, but much more complex for Git again, as in case of failure
                        // we'll have to rollback each source repository which may fail too.
                        // So we just live with this for now - it's not really a problem as failed
                        // fetch accept would lead to not accepting parsed data (which IS atomic)
                        // and resulting state will remain consistent.
                        info!(repository = repository_config.name, "committing fetched states");
                        for status in fetch_statuses {
                            status.accept().await.unwrap();
                        }

                        info!(repository = repository_config.name, "committing new parsed state");
                        parsed_tx.commit().unwrap();

                        info!(repository = repository_config.name, "done");
                        return;
                    }

                    if do_unsafe_fetched_commit {
                        warn!(repository = repository_config.name, "committing fetched states without ensuring their validity by parsing");
                        for status in fetch_statuses {
                            eprintln!("XXX {}", status.state_path.display());
                            status.accept().await.unwrap();
                        }
                    }

                    info!(repository = repository_config.name, "done");
                });
        }

        fetch_joinset.join_all().await;

        info!("done");
    }
}
