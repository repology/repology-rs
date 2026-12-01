// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::fmt::{Debug, Write};
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use time::Date;
use walkdir::WalkDir;

use crate::repositories::types::{BrandColor, HumanReadableDuration};
use crate::utils::serde::deserialize_one_or_many_strings;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryLink {
    pub desc: String,
    pub url: serde_saphyr::SingleQuoted<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageLink {
    pub r#type: String,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone)]
pub struct File {
    pub path: PathBuf,
    pub repositories: Vec<Repository>,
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
            if !res.is_empty() {
                writeln!(res)?;
            }
            writeln!(res, "# From {}", file.path.display())?;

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
