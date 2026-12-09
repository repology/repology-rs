// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use anyhow::{anyhow, bail};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use repology_common::{LinkType, PackageFlags};

use crate::parsing::package_maker::{NameType, PackageMaker};
use crate::parsing::parser::{PackageParser, PackageProcessor};
use crate::parsing::readers::debian::DebianReader;
use crate::parsing::utils::deb::DebianVersionNormalizer;
use crate::parsing::utils::maintainers::extract_maintainers;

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

enum ParserVariant {
    DebianSources,
    // Note: these are different from genuine Debian Packages format,
    // and if we are to support it some point, be sure not to blindly
    // copypaste handling for it, as it will use different fields.
    WakeMeOpsPackages,
    OpenWrtPackages,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct DebianParserOptions {
    pub allowed_vcs_urls_regex: Option<String>,
    pub version_garbage_words: Vec<String>,
}

struct DebianParserBase {
    options: DebianParserOptions,
    allowed_vcs_urls_regex: Option<Regex>,
    version_normalizer: DebianVersionNormalizer,
    parser_variant: ParserVariant,
}

impl DebianParserBase {
    pub fn new(
        options: DebianParserOptions,
        parser_variant: ParserVariant,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            version_normalizer: DebianVersionNormalizer::new(&options.version_garbage_words)?,
            allowed_vcs_urls_regex: options
                .allowed_vcs_urls_regex
                .as_ref()
                .map(|regex| RegexBuilder::new(regex).case_insensitive(true).build())
                .transpose()?,
            options,
            parser_variant,
        })
    }

    fn process_package(
        &self,
        pkgdata: HashMap<String, String>,
        process: &mut dyn PackageProcessor,
    ) -> anyhow::Result<()> {
        let mut pkg = PackageMaker::default();

        match self.parser_variant {
            ParserVariant::DebianSources => {
                if pkgdata.contains_key("Source") {
                    bail!("sanity check failed, unexpected Source field in Debian Sources format");
                }
                pkg.set_names(
                    pkgdata
                        .get("Package")
                        .ok_or_else(|| anyhow!("missing required field Package"))?,
                    NameType::SrcName
                        | NameType::TrackName
                        | NameType::DisplayName
                        | NameType::ProjectNameSeed,
                )?;
                pkg.add_binnames(
                    pkgdata
                        .get("Binary")
                        .map(|s| s.as_str())
                        .unwrap_or_default()
                        .split(", "),
                )?;
            }
            ParserVariant::WakeMeOpsPackages => {
                if pkgdata.contains_key("Source") || pkgdata.contains_key("Binary") {
                    bail!(
                        "sanity check failed, unexpected Source or Binary field in Debian Packages format"
                    );
                }
                pkg.set_names(
                    pkgdata
                        .get("Package")
                        .ok_or_else(|| anyhow!("missing required field Package"))?,
                    NameType::BinName
                        | NameType::TrackName
                        | NameType::DisplayName
                        | NameType::ProjectNameSeed,
                )?;
            }
            ParserVariant::OpenWrtPackages => {
                let source = pkgdata
                    .get("Source")
                    .ok_or_else(|| anyhow!("missing required field Source"))?;
                let package = pkgdata
                    .get("Package")
                    .ok_or_else(|| anyhow!("missing required field Package"))?;

                let pkgpath: Vec<&str> = source.split("/").collect();

                pkg.set_names(package, NameType::BinName | NameType::DisplayName)?;
                pkg.set_names(
                    *pkgpath
                        .last()
                        .expect("split always returns at least one component"),
                    NameType::ProjectNameSeed,
                )?;
                if let Some(arch) = pkgdata.get("Architecture") {
                    pkg.set_arch(arch)?;
                }
                if let Some(url) = pkgdata.get("URL") {
                    pkg.add_link(LinkType::UpstreamHomepage, url)?;
                }
                #[cfg(not(feature = "legacy-compatibility"))]
                if let Some(license) = pkgdata.get("License") {
                    pkg.add_license(license)?;
                }
                pkg.set_extra_field_one(
                    "path",
                    pkgpath[2..]
                        .iter()
                        .copied()
                        .intersperse("/")
                        .collect::<String>(),
                );

                if let Some(cpe_id) = pkgdata.get("CPE-ID") {
                    let cpe_components: Vec<_> = cpe_id.split(':').collect();
                    if cpe_components.len() < 4 {
                        bail!("unable to parse CPE-ID ({cpe_id})");
                    }
                    pkg.set_cpe(cpe_components[2], cpe_components[3])?;
                }

                if pkgpath[2] == "lang" && pkgpath[3] == "python" {
                    // All python modules are in lang/python, but not all of lang/python are python modules
                    // some are prefixed by python- or python3-, some are not
                    // as a result, there's no reliable way to detect python modules and there may be
                    // name clashes, (itsdangerous, xmltodict)
                    // Prevent these by marking as untrusted
                    pkg.set_flags(PackageFlags::Untrusted);
                }

                if pkgpath[2] == "lang" && pkgpath[3] == "erlang" {
                    // modules with their own versions packaged as a single entity
                    pkg.set_flags(PackageFlags::Untrusted);
                }
            }
        }

        let version = pkgdata
            .get("Version")
            .ok_or_else(|| anyhow!("missing required field Version"))?;
        let (normalized_version, flags) = self.version_normalizer.normalize(version);

        pkg.set_version_with_raw(normalized_version, version)?;
        pkg.set_flags(flags);

        if let Some(maintainer) = pkgdata.get("Maintainer") {
            pkg.add_maintainers(extract_maintainers(maintainer))?;
        }
        if let Some(uploaders) = pkgdata.get("Uploaders") {
            pkg.add_maintainers(extract_maintainers(uploaders))?;
        }
        if let Some(section) = pkgdata.get("Section") {
            pkg.add_category(section)?;
        }
        if let Some(homepage) = pkgdata.get("Homepage") {
            pkg.add_link(LinkType::UpstreamHomepage, homepage)?;
        }

        if let Some(regex) = &self.allowed_vcs_urls_regex
            && let Some(vcs_link) = extract_vcs_link(&pkgdata)
            && regex.is_match(vcs_link)
        {
            pkg.add_link(LinkType::PackageSources, vcs_link)?;
        }

        Ok(process(pkg)?)
    }

    fn parse(&self, path: &Path, process: &mut dyn PackageProcessor) -> anyhow::Result<()> {
        for pkgdata in DebianReader::new(File::open_buffered(path)?) {
            self.process_package(pkgdata?, process)?;
        }

        Ok(())
    }
}

pub struct DebianSourcesParser {
    base_parser: DebianParserBase,
}

impl DebianSourcesParser {
    pub fn new(options: DebianParserOptions) -> anyhow::Result<Self> {
        Ok(Self {
            base_parser: DebianParserBase::new(options, ParserVariant::DebianSources)?,
        })
    }
}

impl PackageParser for DebianSourcesParser {
    #[tracing::instrument(name = "DebianSourcesParser", skip_all, fields(options = ?self.base_parser.options))]
    fn parse(&self, path: &Path, process: &mut dyn PackageProcessor) -> anyhow::Result<()> {
        self.base_parser.parse(path, process)
    }
}

pub struct WakeMeOpsPackagesParser {
    base_parser: DebianParserBase,
}

impl WakeMeOpsPackagesParser {
    pub fn new(options: DebianParserOptions) -> anyhow::Result<Self> {
        Ok(Self {
            base_parser: DebianParserBase::new(options, ParserVariant::WakeMeOpsPackages)?,
        })
    }
}

impl PackageParser for WakeMeOpsPackagesParser {
    #[tracing::instrument(name = "WakeMeOpsPackagesParser", skip_all, fields(options = ?self.base_parser.options))]
    fn parse(&self, path: &Path, process: &mut dyn PackageProcessor) -> anyhow::Result<()> {
        self.base_parser.parse(path, process)
    }
}

pub struct OpenWrtPackagesParser {
    base_parser: DebianParserBase,
}

impl OpenWrtPackagesParser {
    pub fn new(options: DebianParserOptions) -> anyhow::Result<Self> {
        Ok(Self {
            base_parser: DebianParserBase::new(options, ParserVariant::OpenWrtPackages)?,
        })
    }
}

impl PackageParser for OpenWrtPackagesParser {
    #[tracing::instrument(name = "OpenWrtPackagesParser", skip_all, fields(options = ?self.base_parser.options))]
    fn parse(&self, path: &Path, process: &mut dyn PackageProcessor) -> anyhow::Result<()> {
        self.base_parser.parse(path, process)
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    parser_test_ok!(
        DebianSourcesParser::new(DebianParserOptions::default()).unwrap(),
        fixture => "ok_debian_sources",
    );

    parser_test_ok!(
        DebianSourcesParser::new(DebianParserOptions{
            allowed_vcs_urls_regex: Some(r"^https://salsa\.debian\.org/".into()),
            ..Default::default()
        }).unwrap(),
        fixture => "ok_debian_sources",
        variant => "allow_vcs_urls",
    );

    parser_test_ok!(
        WakeMeOpsPackagesParser::new(DebianParserOptions::default()).unwrap(),
        fixture => "ok_wakemeops_packages",
    );

    parser_test_ok!(
        OpenWrtPackagesParser::new(DebianParserOptions::default()).unwrap(),
        fixture => "ok_openwrt_packages",
    );
}
