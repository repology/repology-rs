// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_rayon::AsyncThreadPool;
use tracing::{error, info, warn};

use crate::config::{CliArgs, FetchMode, ParseMode, RawCommands};
use crate::fetching::fetcher::FetchStatus;
use crate::fetching::fetchers::create_fetcher_options_yaml;
use crate::fetching::http::Http;
use crate::parsing::error::PackageParsingError;
use crate::parsing::parsers::create_parser_options_yaml;
use crate::repositories_config::RepositoriesConfig;
use crate::ruleset::Ruleset;
use crate::storage::{Storage, normalize_path_component};
use crate::utils::transact_dir::TransactionalDir;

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

async fn raw_command_async(command: &RawCommands, args: &CliArgs) {
    init_logging(args.debug);

    match command {
        RawCommands::Parse {
            parser_name,
            parser_options,
            state_path,
            print,
        } => {
            let mut num_packages: u64 = 0;
            let parser = create_parser_options_yaml(
                parser_name,
                parser_options.as_deref().unwrap_or_default(),
            )
            .unwrap();
            let start = Instant::now();
            parser
                .parse(state_path, &mut |package_maker| {
                    num_packages += 1;
                    if *print {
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
        RawCommands::Fetch {
            fetcher_name,
            state_path,
            fetcher_options,
        } => {
            let fetcher = create_fetcher_options_yaml(fetcher_name, fetcher_options).unwrap();
            let start = Instant::now();

            let fetch_result = fetcher.fetch(state_path, &Http::default()).await.unwrap();
            fetch_result.accept().await.unwrap();

            let duration = Instant::now() - start;
            eprintln!("Fetched in {:.2} sec", duration.as_secs_f64());
        }
        RawCommands::FetchParse {
            parser_name,
            parser_options,
            fetcher_name,
            fetcher_options,
            state_path,
            print,
        } => {
            let parser = create_parser_options_yaml(
                parser_name,
                parser_options.as_deref().unwrap_or_default(),
            )
            .unwrap();
            let fetcher = create_fetcher_options_yaml(fetcher_name, fetcher_options).unwrap();

            let start = Instant::now();
            let fetch_result = fetcher.fetch(state_path, &Http::default()).await.unwrap();
            let duration = Instant::now() - start;

            eprintln!("Fetched in {:.2} sec", duration.as_secs_f64());

            let res: anyhow::Result<(u64, Duration)> = {
                let print = *print;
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
        RawCommands::DumpRuleset { ruleset_path } => {
            let ruleset = Ruleset::parse(ruleset_path).unwrap();
            for rule in &ruleset.rules {
                print!("- {}", rule.to_yaml().unwrap());
            }
        }
        RawCommands::DumpRepositories { repositories_path } => {
            print!(
                "{}",
                RepositoriesConfig::parse(repositories_path)
                    .unwrap()
                    .to_yaml()
                    .unwrap()
            );
        }
        RawCommands::Update {
            repositories_path,
            storage_path,
            fetch_mode,
            parse_mode,
            parse_jobs,
            repository,
        } => {
            let repositories_config =
                Arc::new(RepositoriesConfig::parse(repositories_path).unwrap());
            let storage = Arc::new(Storage::new(storage_path));
            let http = Arc::new(Http::default());
            let parse_pool = Arc::new(
                rayon::ThreadPoolBuilder::new()
                    .num_threads(*parse_jobs)
                    .build()
                    .unwrap(),
            );

            let mut fetch_joinset = tokio::task::JoinSet::new();

            for repository in repositories_config.iter_by_name(repository) {
                let fetch_mode = *fetch_mode;
                let parse_mode = *parse_mode;
                let repositories_config = Arc::clone(&repositories_config);
                let storage = Arc::clone(&storage);
                let http = Arc::clone(&http);
                let parse_pool = Arc::clone(&parse_pool);
                let repository_name = repository.name.clone();
                fetch_joinset.spawn(async move {
                    info!(repository_name, "fetch job started");
                    let repository_config = repositories_config
                        .get_by_name(&repository_name)
                        .expect("repository should still be in the config");

                    let mut fetch_statuses: Vec<FetchStatus> = vec![];
                    // XXX: Each repository individual sources are fetched sequentially.
                    // At first glance, this doesn't matter as politeness won't allow to fetch
                    // them in parallel anyway. In reality, due to tokio mutex FIFO logic,
                    // this leads to very undesired effect of fetching first sources from all
                    // repos, then second sources from all repos and so on, extending each
                    // individual repository fetch period to almost overall update operation
                    // period. This can be fixed by feting each source concurrently.
                    for source_config in &repository_config.sources {
                        let fetch_path = storage.fetched_path(repository_config, source_config);
                        // Creating parent directory here, for fetcher to be aware when it's
                        // first time fetch; XXX: instead, transactfs should use its own
                        // subdirs
                        std::fs::create_dir_all(fetch_path.parent().unwrap()).unwrap();
                        let fetcher = source_config
                            .spawn_fetcher()
                            .expect("should be able to spawn fetcher");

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

                    let parsed_path = storage.parsed_path(repository_config);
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

                        info!(repository = repository_name, "running parse jobs");

                        for (source_config, fetch_status) in
                            repository_config.sources.iter().zip(fetch_statuses.iter())
                        {
                            let fetched_path = fetch_status.state_path.clone();
                            let parsed_path = parsed_tx.path.join(normalize_path_component(&source_config.name));
                            let repository_name = repository_name.clone(); // XXX: may used scopes here
                            // Creating parent directory here, for fetcher to be aware when it's
                            // first time fetch; XXX: instead, transactfs should use its own
                            // subdirs
                            let parser = source_config
                                .spawn_parser()
                                .expect("should be able to spawn parser");
                            parse_pool.spawn_fifo_async(move || -> anyhow::Result<()> {
                                info!(
                                    repository_name,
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
                                info!(repository_name, "parse job succeeded");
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
                        info!(repository = repository_name, "committing fetched states");
                        for status in fetch_statuses {
                            status.accept().await.unwrap();
                        }

                        info!(repository = repository_name, "committing new parsed state");
                        parsed_tx.commit().unwrap();

                        info!(repository = repository_name, "done");
                        return;
                    }

                    if do_unsafe_fetched_commit {
                        warn!(repository = repository_name, "committing fetched states without ensuring their validity by parsing");
                        for status in fetch_statuses {
                            eprintln!("XXX {}", status.state_path.display());
                            status.accept().await.unwrap();
                        }
                    }

                    info!(repository = repository_name, "done");
                });
            }

            fetch_joinset.join_all().await;

            info!("done");
        }
    }
}

pub fn raw_command(command: &RawCommands, args: &CliArgs) {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(raw_command_async(command, args));
}
