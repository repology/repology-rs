// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use anyhow::anyhow;
use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use repology_common::LinkType;

use crate::parsing::package_maker::{NameType, PackageMaker};
use crate::parsing::parser::{PackageParser, PackageProcessor};
use crate::parsing::readers::debian::DebianReader;
use crate::parsing::utils::deb::DebianVersionNormalizer;
use crate::parsing::utils::maintainers::extract_maintainers;

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct DebianSourcesParserOptions {
    pub allowed_vcs_urls_regex: Option<String>,
    pub version_garbage_words: Vec<String>,
}

pub struct DebianSourcesParser {
    options: DebianSourcesParserOptions,
    allowed_vcs_urls_regex: Option<Regex>,
    version_normalizer: DebianVersionNormalizer,
}

fn extract_vcs_link(pkgdata: &HashMap<String, String>) -> Option<&str> {
    pkgdata
        .get("Vcs-Browser")
        .or_else(|| {
            // Assorted keys like Vcs-Git, Vcs-Svn, Vcs-Bzr, Vcs-Cvs
            // Assuming that only one kind is defined for a package,
            // so picking stably random one
            pkgdata.keys().filter(|k| k.starts_with("Vcs-")).min()
        })
        .map(|v| v.as_str())
}

impl DebianSourcesParser {
    pub fn new(options: DebianSourcesParserOptions) -> anyhow::Result<Self> {
        Ok(Self {
            version_normalizer: DebianVersionNormalizer::new(&options.version_garbage_words)?,
            allowed_vcs_urls_regex: options
                .allowed_vcs_urls_regex
                .as_ref()
                .map(|regex| RegexBuilder::new(regex).case_insensitive(true).build())
                .transpose()?,
            options,
        })
    }

    fn process_package(
        &self,
        pkgdata: HashMap<String, String>,
        process: &mut dyn PackageProcessor,
    ) -> anyhow::Result<()> {
        let mut pkg = PackageMaker::default();

        pkg.set_names(
            pkgdata
                .get("Package")
                .ok_or_else(|| anyhow!("missing required field Package"))?,
            NameType::SrcName
                | NameType::TrackName
                | NameType::DisplayName
                | NameType::ProjectNameSeed,
        );
        pkg.add_binnames(
            pkgdata
                .get("Binary")
                .map(|s| s.as_str())
                .unwrap_or_default()
                .split(", "),
        );

        let version = pkgdata
            .get("Version")
            .ok_or_else(|| anyhow!("missing required field Version"))?;
        let (normalized_version, flags) = self.version_normalizer.normalize(version);

        pkg.set_version_with_raw(normalized_version, version);
        pkg.set_flags(flags);

        pkgdata.get("Maintainer").inspect(|v| {
            pkg.add_maintainers(extract_maintainers(v));
        });
        pkgdata.get("Uploaders").inspect(|v| {
            pkg.add_maintainers(extract_maintainers(v));
        });
        pkgdata.get("Section").inspect(|v| {
            pkg.add_category(*v);
        });
        pkgdata.get("Homepage").inspect(|v| {
            pkg.add_link(LinkType::UpstreamHomepage, *v);
        });

        if let Some(regex) = &self.allowed_vcs_urls_regex
            && let Some(vcs_link) = extract_vcs_link(&pkgdata)
            && regex.is_match(vcs_link)
        {
            pkg.add_link(LinkType::PackageSources, vcs_link);
        }

        Ok(process(pkg)?)
    }
}

impl PackageParser for DebianSourcesParser {
    #[tracing::instrument(name = "DebianSourcesParser", skip_all, fields(options = ?self.options))]
    fn parse(&self, path: &Path, process: &mut dyn PackageProcessor) -> anyhow::Result<()> {
        for pkgdata in DebianReader::new(File::open_buffered(path)?) {
            self.process_package(pkgdata?, process)?;
        }

        Ok(())
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    parser_test_ok!(
        DebianSourcesParser::new(DebianSourcesParserOptions::default()).unwrap(),
        fixture => "ok",
    );
}
