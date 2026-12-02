// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

#![expect(dead_code, reason = "consumer code not there yet")]

pub mod raw;
pub mod types;

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, anyhow};
use time::Date;

use repology_common::{LinkType, RepositoryType};

use crate::fetching::fetcher::Fetcher;
use crate::fetching::fetchers::create_fetcher_options_json;
use crate::parsing::parser::PackageParser;
use crate::parsing::parsers::create_parser_options_json;
use crate::repositories::types::{BrandColor, HumanReadableDuration};

pub struct RepositoryLink {
    pub desc: String,
    pub url: String,
}

impl From<raw::RepositoryLink> for RepositoryLink {
    fn from(raw: raw::RepositoryLink) -> Self {
        Self {
            desc: raw.desc,
            url: raw.url.0,
        }
    }
}

pub struct PackageLink {
    pub r#type: LinkType,
    pub url: String,
    pub priority: Option<u32>,
}

impl From<raw::PackageLink> for PackageLink {
    fn from(raw: raw::PackageLink) -> Self {
        Self {
            r#type: raw.r#type.into(),
            url: raw.url.0,
            priority: raw.priority,
        }
    }
}

pub struct Source {
    pub name: String,
    pub fetcher: Arc<dyn Fetcher>,
    pub parser: Arc<dyn PackageParser>,
    pub subrepo: Option<String>,
    pub packagelinks: Vec<PackageLink>,
}

impl TryFrom<raw::Source> for Source {
    type Error = anyhow::Error;

    fn try_from(raw: raw::Source) -> anyhow::Result<Self> {
        let (fetcher, parser) = try {
            let fetcher = {
                let mut spec = raw.fetcher;
                let map = spec
                    .as_object_mut()
                    .ok_or_else(|| anyhow!("fetcher spec is not an object"))?;
                let class = map
                    .remove("class")
                    .ok_or_else(|| anyhow!("fetcher spec does not contain `class`"))?;

                create_fetcher_options_json(
                    class
                        .as_str()
                        .ok_or_else(|| anyhow!("fetcher class is not a string"))?,
                    spec,
                )
                .with_context(|| "failed to spawn fetcher".to_string())?
            };

            let parser = {
                let mut spec = raw.parser;
                let map = spec
                    .as_object_mut()
                    .ok_or_else(|| anyhow!("parser spec is not an object"))?;
                let class = map
                    .remove("class")
                    .ok_or_else(|| anyhow!("parser spec does not contain `class`"))?;

                create_parser_options_json(
                    class
                        .as_str()
                        .ok_or_else(|| anyhow!("parser class is not a string"))?,
                    spec,
                )
                .with_context(|| "failed to spawn parser".to_string())?
            };

            (fetcher, parser)
        }
        .with_context(|| format!("failed to parse source `{}`", raw.name))?;

        Ok(Self {
            name: raw.name,
            fetcher: fetcher.into(),
            parser: parser.into(),
            subrepo: raw.subrepo,
            packagelinks: raw.packagelinks.into_iter().map(From::from).collect(),
        })
    }
}

pub struct Repository {
    pub name: String,
    pub sortname: Option<String>,
    pub r#type: RepositoryType,
    pub desc: String,
    pub statsgroup: Option<String>,
    pub singular: Option<String>,
    pub family: String,
    pub ruleset: Vec<String>,
    pub color: Option<BrandColor>,
    pub minpackages: u64,
    pub update_period: Option<HumanReadableDuration>,
    pub pessimized: Option<String>,
    pub valid_till: Option<Date>,
    pub default_maintainer: Option<String>,
    pub sources: Vec<Arc<Source>>,
    pub shadow: bool,
    pub incomplete: bool,
    pub repolinks: Vec<RepositoryLink>,
    pub packagelinks: Vec<PackageLink>,
    pub groups: Vec<String>,
}

impl TryFrom<raw::Repository> for Repository {
    type Error = anyhow::Error;

    fn try_from(raw: raw::Repository) -> anyhow::Result<Self> {
        let sources = try {
            raw.sources
                .into_iter()
                .map(|raw_source| Source::try_from(raw_source).map(Arc::new))
                .try_collect()?
        }
        .with_context(|| format!("failed to parse repository `{}`", raw.name))?;

        Ok(Self {
            name: raw.name,
            sortname: raw.sortname,
            r#type: raw.r#type.into(),
            desc: raw.desc,
            statsgroup: raw.statsgroup,
            singular: raw.singular,
            family: raw.family,
            ruleset: raw.ruleset.0,
            color: raw.color,
            minpackages: raw.minpackages,
            update_period: raw.update_period,
            pessimized: raw.pessimized,
            valid_till: raw.valid_till,
            default_maintainer: raw.default_maintainer,
            sources,
            shadow: raw.shadow,
            incomplete: raw.incomplete,
            repolinks: raw.repolinks.into_iter().map(From::from).collect(),
            packagelinks: raw.packagelinks.into_iter().map(From::from).collect(),
            groups: raw.groups.0,
        })
    }
}

pub struct RepositoryRegistry {
    pub repositories: Vec<Arc<Repository>>,
}

impl TryFrom<raw::RepositoryRegistry> for RepositoryRegistry {
    type Error = anyhow::Error;

    fn try_from(raw: raw::RepositoryRegistry) -> anyhow::Result<Self> {
        Ok(Self {
            repositories: raw
                .files
                .into_iter()
                .flat_map(|file| file.repositories.into_iter())
                .map(|raw_repository| Repository::try_from(raw_repository.0).map(Arc::new))
                .try_collect()?,
        })
    }
}

impl RepositoryRegistry {
    pub fn parse(path: &Path) -> anyhow::Result<Self> {
        raw::RepositoryRegistry::parse(path)?.try_into()
    }

    pub fn get_by_name(&self, name: &str) -> Option<Arc<Repository>> {
        self.repositories
            .iter()
            .find(|repository| repository.name == name)
            .cloned()
    }

    pub fn iter_by_alias<'a>(&'a self, needle: &'a str) -> impl Iterator<Item = Arc<Repository>> {
        self.repositories
            .iter()
            .filter(move |repository| {
                repository.name == needle || repository.groups.iter().any(|group| group == needle)
            })
            .cloned()
    }
}

pub struct RepositoryHandle {
    config: Arc<RepositoryRegistry>,
    num_repository: usize,
}

pub struct SourceHandle {
    config: Arc<RepositoryRegistry>,
    num_repository: usize,
    num_source: usize,
}

pub struct FetcherHandle {}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use serde_json::json;

    use super::*;

    fn spawn_raw_source(parser_spec: serde_json::Value) -> raw::Source {
        raw::Source {
            name: "foo".to_string(),
            fetcher: json!({"class": "FileFetcher"}),
            parser: parser_spec,
            subrepo: None,
            packagelinks: vec![],
        }
    }

    fn source_construct_error(parser_spec: serde_json::Value) -> String {
        format!(
            "{:#}",
            Source::try_from(spawn_raw_source(parser_spec))
                .err()
                .expect("expected to error")
        )
    }

    #[test]
    fn test_source_spec() {
        _ = Source::try_from(spawn_raw_source(json!({"class": "RepodataParser"}))).unwrap();
    }

    #[test]
    fn test_source_spec_error_non_object() {
        insta::assert_snapshot!(
            source_construct_error(json!("class")),
            @"failed to parse source `foo`: parser spec is not an object"
        );
    }

    #[test]
    fn test_source_spec_error_no_class() {
        insta::assert_snapshot!(
            source_construct_error(json!({})),
            @"failed to parse source `foo`: parser spec does not contain `class`"
        );
    }

    #[test]
    fn test_source_spec_error_bad_class() {
        insta::assert_snapshot!(
            source_construct_error(json!({"class": "NoSuchParser"})),
            @"failed to parse source `foo`: failed to spawn parser: unknown parser class name `NoSuchParser`"
        );
    }

    #[test]
    fn test_source_spec_error_bad_param() {
        insta::assert_snapshot!(
            source_construct_error(json!({"class": "RepodataParser", "no_such_param": true})),
            @"failed to parse source `foo`: failed to spawn parser: unknown field `no_such_param`, expected one of `allow_src`, `allow_bin`, `disttags`, `binnames_from_provides`"
        );
    }
}
