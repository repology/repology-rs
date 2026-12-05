// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_saphyr::{FlowSeq, SpaceAfter};
use serde_with::{formats::PreferOne, serde_as};
use time::Date;
use walkdir::WalkDir;

use crate::repositories::types::{BrandColor, HumanReadableDuration};
use crate::utils::serde::FlowSeqOneOrMany;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepositoryType {
    Repository,
    Site,
    Modules,
}

// TODO: may use enum_convert or enum_to_enum to remove this boilerplate
impl From<RepositoryType> for repology_common::RepositoryType {
    fn from(raw: RepositoryType) -> Self {
        match raw {
            RepositoryType::Repository => repology_common::RepositoryType::Repository,
            RepositoryType::Site => repology_common::RepositoryType::Site,
            RepositoryType::Modules => repology_common::RepositoryType::Modules,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LinkType {
    UpstreamHomepage,
    UpstreamDownload,
    UpstreamRepository,
    UpstreamIssueTracker,
    ProjectHomepage,
    PackageHomepage,
    PackageDownload,
    PackageSources,
    PackageIssueTracker,
    PackageRecipe,
    PackageRecipeRaw,
    PackagePatch,
    PackagePatchRaw,
    PackageBuildLog,
    PackageBuildLogRaw,
    PackageNewVersionChecker,
    UpstreamDocumentation,
    UpstreamChangelog,
    ProjectDownload,
    UpstreamDonation,
    UpstreamDiscussion,
    UpstreamCoverage,
    UpstreamCi,
    UpstreamWiki,
    PackageStatistics,
    PackageBuildStatus,
    PackageBuildLogs,
    UpstreamDownloadPage,
}

// TODO: may use enum_convert or enum_to_enum to remove this boilerplate
impl From<LinkType> for repology_common::LinkType {
    fn from(raw: LinkType) -> Self {
        match raw {
            LinkType::UpstreamHomepage => repology_common::LinkType::UpstreamHomepage,
            LinkType::UpstreamDownload => repology_common::LinkType::UpstreamDownload,
            LinkType::UpstreamRepository => repology_common::LinkType::UpstreamRepository,
            LinkType::UpstreamIssueTracker => repology_common::LinkType::UpstreamIssueTracker,
            LinkType::ProjectHomepage => repology_common::LinkType::ProjectHomepage,
            LinkType::PackageHomepage => repology_common::LinkType::PackageHomepage,
            LinkType::PackageDownload => repology_common::LinkType::PackageDownload,
            LinkType::PackageSources => repology_common::LinkType::PackageSources,
            LinkType::PackageIssueTracker => repology_common::LinkType::PackageIssueTracker,
            LinkType::PackageRecipe => repology_common::LinkType::PackageRecipe,
            LinkType::PackageRecipeRaw => repology_common::LinkType::PackageRecipeRaw,
            LinkType::PackagePatch => repology_common::LinkType::PackagePatch,
            LinkType::PackagePatchRaw => repology_common::LinkType::PackagePatchRaw,
            LinkType::PackageBuildLog => repology_common::LinkType::PackageBuildLog,
            LinkType::PackageBuildLogRaw => repology_common::LinkType::PackageBuildLogRaw,
            LinkType::PackageNewVersionChecker => {
                repology_common::LinkType::PackageNewVersionChecker
            }
            LinkType::UpstreamDocumentation => repology_common::LinkType::UpstreamDocumentation,
            LinkType::UpstreamChangelog => repology_common::LinkType::UpstreamChangelog,
            LinkType::ProjectDownload => repology_common::LinkType::ProjectDownload,
            LinkType::UpstreamDonation => repology_common::LinkType::UpstreamDonation,
            LinkType::UpstreamDiscussion => repology_common::LinkType::UpstreamDiscussion,
            LinkType::UpstreamCoverage => repology_common::LinkType::UpstreamCoverage,
            LinkType::UpstreamCi => repology_common::LinkType::UpstreamCi,
            LinkType::UpstreamWiki => repology_common::LinkType::UpstreamWiki,
            LinkType::PackageStatistics => repology_common::LinkType::PackageStatistics,
            LinkType::PackageBuildStatus => repology_common::LinkType::PackageBuildStatus,
            LinkType::PackageBuildLogs => repology_common::LinkType::PackageBuildLogs,
            LinkType::UpstreamDownloadPage => repology_common::LinkType::UpstreamDownloadPage,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryLink {
    pub desc: String,
    pub url: serde_saphyr::SingleQuoted<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageLink {
    pub r#type: LinkType,
    pub url: serde_saphyr::SingleQuoted<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repository {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sortname: Option<String>,
    pub r#type: RepositoryType,
    pub desc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statsgroup: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub singular: Option<String>,
    pub family: String,
    #[serde_as(as = "FlowSeqOneOrMany<_, PreferOne>")]
    pub ruleset: FlowSeq<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<BrandColor>,
    pub minpackages: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_period: Option<HumanReadableDuration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pessimized: Option<String>,
    #[serde(skip_serializing)]
    pub parse_with_rust: Option<bool>,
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
    pub groups: FlowSeq<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct File {
    pub path: PathBuf,
    pub repositories: Vec<SpaceAfter<Repository>>,
}

#[derive(Debug, Clone)]
pub struct RepositoryRegistry {
    pub files: Vec<File>,
}

impl RepositoryRegistry {
    pub fn parse(registry_path: &Path) -> anyhow::Result<Self> {
        let mut files: Vec<File> = vec![];

        for entry in WalkDir::new(registry_path).sort_by_file_name().into_iter() {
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

                files.push(File {
                    path: entry
                        .path()
                        .strip_prefix(registry_path)
                        .expect("path from walk should be relative to root")
                        .to_path_buf(),
                    repositories: serde_saphyr::from_str(&yaml).with_context(|| {
                        format!(
                            "failed to parse repositories config {}",
                            entry.path().display()
                        )
                    })?,
                });
            }
        }
        Ok(Self { files })
    }

    pub fn dump_to_string(&self) -> anyhow::Result<String> {
        let mut res = String::new();
        for file in &self.files {
            serde_saphyr::to_fmt_writer(&mut res, &file.repositories)?;
        }
        Ok(res)
    }

    pub fn dump_to_directory(&self, target_dir: &Path) -> anyhow::Result<()> {
        for file in &self.files {
            serde_saphyr::to_io_writer(
                &mut std::fs::File::create(target_dir.join(&file.path))?,
                &file.repositories,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use insta::{assert_debug_snapshot, assert_snapshot};

    use super::*;

    #[test]
    fn test_all() {
        let path = Path::new("src/fixtures/repositories_config/allflags");
        let repositories =
            RepositoryRegistry::parse(path).expect("repositories config should be parsable");
        assert_debug_snapshot!(repositories);
        assert_snapshot!(repositories.dump_to_string().unwrap());
    }
}
