// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt::Debug;
use std::path::Path;

use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};
use time::Date;
use walkdir::WalkDir;

use crate::fetching::fetcher::Fetcher;
use crate::fetching::fetchers::create_fetcher_options_json;
use crate::parsing::parser::PackageParser;
use crate::parsing::parsers::create_parser_options_json;
use crate::utils::serde::{BrandColor, HumanReadableDuration, deserialize_one_or_many_strings};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryLink {
    pub desc: String,
    pub url: serde_saphyr::SingleQuoted<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageLink {
    pub r#type: String,
    pub url: serde_saphyr::SingleQuoted<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub name: String,
    pub fetcher: serde_json::Value,
    pub parser: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subrepo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packagelinks: Vec<PackageLink>,
}

impl Source {
    pub fn spawn_fetcher(&self) -> anyhow::Result<Box<dyn Fetcher>> {
        // XXX: we should instead spawn all fetchers while parsing the config
        let mut spec = self.fetcher.clone();
        let map = spec
            .as_object_mut()
            .ok_or_else(|| anyhow!("fetcher spec should be an object"))?;
        let class = map
            .remove("class")
            .ok_or_else(|| anyhow!("fetcher spec should contain class name"))?;

        Ok(create_fetcher_options_json(
            class
                .as_str()
                .ok_or_else(|| anyhow!("fetcher class name should be a string"))?,
            spec,
        )?)
    }

    pub fn spawn_parser(&self) -> anyhow::Result<Box<dyn PackageParser>> {
        // XXX: we should instead spawn all parsers while parsing the config
        let mut spec = self.parser.clone();
        let map = spec
            .as_object_mut()
            .ok_or_else(|| anyhow!("parser spec should be an object"))?;
        let class = map
            .remove("class")
            .ok_or_else(|| anyhow!("parser spec should contain class name"))?;

        create_parser_options_json(
            class
                .as_str()
                .ok_or_else(|| anyhow!("parser class name should be a string"))?,
            spec,
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repository {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sortname: Option<String>,
    pub r#type: String,
    pub desc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statsgroup: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub singular: Option<String>,
    pub family: String,
    #[serde(deserialize_with = "deserialize_one_or_many_strings")]
    pub ruleset: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<BrandColor>,
    pub minpackages: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_period: Option<HumanReadableDuration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pessimized: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_till: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_maintainer: Option<String>,
    pub sources: Vec<Source>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shadow: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incomplete: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repolinks: Vec<RepositoryLink>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packagelinks: Vec<PackageLink>,
    pub groups: serde_saphyr::FlowSeq<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RepositoriesConfig {
    pub repositories: Vec<serde_saphyr::SpaceAfter<Repository>>,
}

impl RepositoriesConfig {
    pub fn parse(path: &Path) -> anyhow::Result<Self> {
        let mut repositories: Vec<Repository> = vec![];

        for entry in WalkDir::new(path).sort_by_file_name().into_iter() {
            let entry = entry?;
            if entry.file_type().is_file()
                && entry
                    .file_name()
                    .to_str()
                    .is_some_and(|filename| filename.ends_with(".yaml"))
            {
                let template = std::fs::read_to_string(entry.path()).with_context(|| {
                    format!(
                        "failed to read repositories config {}",
                        entry.path().display()
                    )
                })?;

                let use_tera = template.contains("# parse_with_tera")
                    && !template.contains("# parse_with_jinja");

                let yaml: String = if use_tera {
                    tera::Tera::one_off(&template, &tera::Context::new(), false).with_context(
                        || {
                            format!(
                                "failed to preprocess repositories config with tera {}",
                                entry.path().display()
                            )
                        },
                    )?
                } else {
                    use pyo3::ffi::c_str;
                    use pyo3::prelude::*;
                    use pyo3::types::{PyDict, PyString};

                    Python::attach(|py| -> PyResult<String> {
                        let locals = PyDict::new(py);
                        locals.set_item("jinja2", py.import("jinja2")?)?;
                        locals.set_item("input", PyString::from_bytes(py, template.as_bytes())?)?;
                        let code = c_str!("jinja2.Template(input).render()");
                        let output: String = py.eval(code, None, Some(&locals))?.extract()?;

                        Ok(output)
                    })
                    .with_context(|| {
                        format!(
                            "failed to preprocess repositories config with python {}",
                            entry.path().display()
                        )
                    })?
                };

                let mut chunk: Vec<Repository> =
                    serde_saphyr::from_str(&yaml).with_context(|| {
                        format!(
                            "failed to parse repositories config {}",
                            entry.path().display()
                        )
                    })?;
                repositories.append(&mut chunk);
            }
        }

        Ok(Self {
            repositories: repositories
                .into_iter()
                .map(serde_saphyr::SpaceAfter)
                .collect(),
        })
    }

    pub fn to_yaml(&self) -> anyhow::Result<String> {
        Ok(serde_saphyr::to_string(&self.repositories)?)
    }

    pub fn get_by_name<'a>(&'a self, name: &str) -> Option<&'a Repository> {
        self.repositories
            .iter()
            .find(|repository| repository.0.name == name)
            .map(|repository| &repository.0)
    }

    pub fn iter_by_name<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Repository> {
        self.repositories
            .iter()
            .filter(move |repository| {
                repository.0.name == name || repository.0.groups.0.iter().any(|alias| alias == name)
            })
            .map(|repository| &repository.0)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use insta::assert_debug_snapshot;

    use super::*;

    #[test]
    fn test_allflags() {
        let path = Path::new("src/fixtures/repositories_config/allflags");
        let res = RepositoriesConfig::parse(path).expect("repositories config should be parsable");
        assert_debug_snapshot!(res);
    }
}
