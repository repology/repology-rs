// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

pub mod normalization;

use std::borrow::Cow;
use std::collections::HashMap;

use bitflags::bitflags;
use itertools::Itertools;
use serde::Serialize;

use repology_common::{LinkType, PackageFlags};

use crate::package::{ExtraField, Link, ParsedPackage};
use crate::parsing::error::PackageParsingError;
use crate::parsing::utils::version::VersionStripper;

const MAX_SUMMARY_LENGTH: usize = 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LogSeverity {
    Notice,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogLine {
    severity: LogSeverity,
    message: String,
}

// TODO: rename to PackageBuilder
// TODO: Serialize is currently only needed for parse_for_python,
// may be removed when python is dropped
#[derive(Debug, Clone, Default, Serialize)]
pub struct PackageMaker {
    #[serde(skip_serializing_if = "Option::is_none")]
    subrepo: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    srcname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    binname: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    binnames: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trackname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visiblename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    projectname_seed: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    rawversion: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    arch: Option<String>,

    maintainers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    licenses: Vec<String>,

    #[serde(skip_serializing_if = "HashMap::is_empty")]
    extrafields: HashMap<String, ExtraField>,

    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_vendor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_product: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_edition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_sw_edition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_target_sw: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_target_hw: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpe_other: Option<String>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    links: Vec<Link>,

    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,

    #[serde(skip_serializing_if = "PackageFlags::is_empty")]
    flags: PackageFlags,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    flavors: Vec<String>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    log_lines: Vec<LogLine>,
}

bitflags! {
    #[derive(Default, Debug, PartialEq, Clone, Copy, Eq)]
    pub struct NameType: u32 {
        const SrcName         = 1 << 0;
        const BinName         = 1 << 1;
        const TrackName       = 1 << 2;
        const DisplayName     = 1 << 3;
        const ProjectNameSeed = 1 << 4;
    }
}

#[derive(thiserror::Error, Debug)]
pub enum PackageMakerError {
    #[error("invalid value passed for `{field}`: {error}")]
    InvalidFieldValue {
        field: &'static str,
        error: normalization::NormalizationError,
    },
    #[error("field `{field}` too long")]
    FieldTooLong { field: &'static str },
}

trait InField<T> {
    fn in_field(self, field: &'static str) -> Result<T, PackageMakerError>;
}

impl<T> InField<T> for Result<T, normalization::NormalizationError> {
    fn in_field(self, field: &'static str) -> Result<T, PackageMakerError> {
        self.map_err(|error| PackageMakerError::InvalidFieldValue { field, error })
    }
}

impl PackageMaker {
    pub fn set_names<'a>(
        &mut self,
        name: impl Into<Cow<'a, str>>,
        name_types: NameType,
    ) -> Result<&mut Self, PackageMakerError> {
        let mut name = Some(
            normalization::normalize_string(name.into())
                .in_field("name")?
                .into_owned(),
        );
        let mut num_clones = name_types.bits().count_ones();
        let mut clone_name = move || {
            // when N copies are needed, this clones N-1 times
            num_clones -= 1;
            if num_clones > 0 {
                name.as_ref()
                    .expect("name already consumed: clone count mismatch")
                    .clone()
            } else {
                name.take()
                    .expect("name already consumed: clone count mismatch")
            }
        };
        if name_types.contains(NameType::SrcName) {
            self.srcname = Some(clone_name());
        }
        if name_types.contains(NameType::BinName) {
            self.binname = Some(clone_name());
        }
        if name_types.contains(NameType::TrackName) {
            self.trackname = Some(clone_name());
        }
        if name_types.contains(NameType::DisplayName) {
            self.visiblename = Some(clone_name());
        }
        if name_types.contains(NameType::ProjectNameSeed) {
            self.projectname_seed = Some(clone_name());
        }
        Ok(self)
    }

    pub fn add_binname<'a>(
        &mut self,
        binname: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        self.binnames.push(
            normalization::normalize_string(binname.into())
                .in_field("binnames")?
                .into_owned(),
        );
        Ok(self)
    }

    pub fn add_binnames<'a>(
        &mut self,
        binnames: impl IntoIterator<Item = impl Into<Cow<'a, str>>>,
    ) -> Result<&mut Self, PackageMakerError> {
        for binname in binnames.into_iter() {
            self.add_binname(binname)?;
        }
        Ok(self)
    }

    pub fn set_version<'a>(
        &mut self,
        version: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        let version = normalization::normalize_string(version.into())
            .in_field("version")?
            .into_owned();
        self.rawversion = Some(version.clone());
        self.version = Some(version);
        Ok(self)
    }

    pub fn set_version_with_raw<'a>(
        &mut self,
        version: impl Into<Cow<'a, str>>,
        raw_version: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        self.rawversion = Some(
            normalization::normalize_string(raw_version.into())
                .in_field("raw_version")?
                .into_owned(),
        );
        self.version = Some(
            normalization::normalize_string(version.into())
                .in_field("version")?
                .into_owned(),
        );
        Ok(self)
    }

    pub fn set_version_stripped<'a>(
        &mut self,
        version: impl Into<Cow<'a, str>>,
        stripper: &VersionStripper,
    ) -> Result<&mut Self, PackageMakerError> {
        let version = normalization::normalize_string(version.into())
            .in_field("version")?
            .into_owned();
        let stripped = stripper.apply(&version).to_string();
        self.rawversion = Some(version);
        self.version = Some(stripped);
        Ok(self)
    }

    pub fn set_summary<'a>(
        &mut self,
        summary: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        let summary = match normalization::normalize_string(summary.into()) {
            Ok(summary) => summary.into_owned(),
            Err(error) => {
                self.log_error(format!("bad `summary`: {}", error));
                return Ok(self);
            }
        };
        if summary.len() > MAX_SUMMARY_LENGTH {
            self.log_error("`summary` is too long");
            return Ok(self);
        }
        self.summary = Some(summary);
        Ok(self)
    }

    pub fn add_maintainer<'a>(
        &mut self,
        maintainer: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        let maintainer = normalization::lowercase_string(
            normalization::normalize_string(maintainer.into()).in_field("maintainer")?,
        )
        .into_owned();
        self.maintainers.push(maintainer);
        Ok(self)
    }

    pub fn add_maintainers<'a>(
        &mut self,
        maintainers: impl IntoIterator<Item = impl Into<Cow<'a, str>>>,
    ) -> Result<&mut Self, PackageMakerError> {
        for maintainer in maintainers.into_iter() {
            self.add_maintainer(maintainer)?;
        }
        Ok(self)
    }

    pub fn add_category<'a>(
        &mut self,
        category: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        // TODO: allow multiple categories with unicalization
        if self.category.is_none() {
            let category = normalization::normalize_string(category.into())
                .in_field("category")?
                .into_owned();
            self.category = Some(category);
        }
        Ok(self)
    }

    pub fn add_categories<'a>(
        &mut self,
        categories: impl IntoIterator<Item = impl Into<Cow<'a, str>>>,
    ) -> Result<&mut Self, PackageMakerError> {
        for category in categories.into_iter() {
            self.add_category(category)?;
        }
        Ok(self)
    }

    pub fn add_license<'a>(
        &mut self,
        license: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        let license = normalization::normalize_string(license.into())
            .in_field("license")?
            .into_owned();
        self.licenses.push(license);
        Ok(self)
    }

    pub fn add_licenses<'a>(
        &mut self,
        licenses: impl IntoIterator<Item = impl Into<Cow<'a, str>>>,
    ) -> Result<&mut Self, PackageMakerError> {
        for license in licenses.into_iter() {
            self.add_license(license)?;
        }
        Ok(self)
    }

    pub fn add_link<'a>(
        &mut self,
        link_type: LinkType,
        url: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        let url = match normalization::normalize_url(url.into()) {
            Ok(url) => url,
            Err(error) => {
                self.log_error(format!("bad `link`: {}", error));
                return Ok(self);
            }
        };
        if let Some((url, fragment)) = url.split_once('#') {
            self.links.push(Link {
                r#type: link_type,
                url: url.into(),
                fragment: Some(fragment.into()),
            });
        } else {
            self.links.push(Link {
                r#type: link_type,
                url,
                fragment: None,
            });
        }
        Ok(self)
    }

    pub fn add_links<'a>(
        &mut self,
        link_type: LinkType,
        urls: impl IntoIterator<Item = impl Into<Cow<'a, str>>>,
    ) -> Result<&mut Self, PackageMakerError> {
        for url in urls {
            self.add_link(link_type, url)?;
        }
        Ok(self)
    }

    pub fn set_extra_field_one(&mut self, name: &str, value: impl Into<String>) -> &mut Self {
        self.extrafields
            .insert(name.to_string(), ExtraField::OneValue(value.into()));
        self
    }

    pub fn set_extra_field_many(
        &mut self,
        name: &str,
        values: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        let vec: Vec<_> = values.into_iter().map(|v| v.into()).collect();
        if !vec.is_empty() {
            self.extrafields
                .insert(name.to_string(), ExtraField::ManyValues(vec));
        }
        self
    }

    pub fn set_arch<'a>(
        &mut self,
        arch: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        let arch = normalization::normalize_string(arch.into())
            .in_field("arch")?
            .into_owned();
        self.arch = Some(arch);
        Ok(self)
    }

    pub fn set_flags(&mut self, flags: PackageFlags) -> &mut Self {
        self.flags |= flags;
        self
    }

    // TODO: Switch these to plain tracing logging, which is captured
    // during package parsing with tracing::subscriber::with_default
    pub fn log_info(&mut self, message: impl Into<String>) -> &mut Self {
        self.log_lines.push(LogLine {
            severity: LogSeverity::Notice,
            message: message.into(),
        });
        self
    }

    pub fn log_warn(&mut self, message: impl Into<String>) -> &mut Self {
        self.log_lines.push(LogLine {
            severity: LogSeverity::Warning,
            message: message.into(),
        });
        self
    }

    pub fn log_error(&mut self, message: impl Into<String>) -> &mut Self {
        self.log_lines.push(LogLine {
            severity: LogSeverity::Error,
            message: message.into(),
        });
        self
    }

    pub fn clear_flags(&mut self, flags: PackageFlags) -> &mut Self {
        self.flags &= !flags;
        self
    }

    pub fn set_cpe<'a>(
        &mut self,
        vendor: impl Into<Cow<'a, str>>,
        product: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        self.cpe_vendor = Some(
            normalization::normalize_string(vendor.into())
                .in_field("cpe_vendor")?
                .into_owned(),
        );
        self.cpe_product = Some(
            normalization::normalize_string(product.into())
                .in_field("cpe_product")?
                .into_owned(),
        );
        Ok(self)
    }

    pub fn finalize(self) -> Result<ParsedPackage, PackageParsingError> {
        let projectname_seed = self
            .projectname_seed
            .ok_or(PackageParsingError::MissingProjectNameSeed)?;
        if projectname_seed.is_empty() {
            return Err(PackageParsingError::EmptyProjectNameSeed);
        }

        let visiblename = self
            .visiblename
            .ok_or(PackageParsingError::MissingVisibleName)?;
        if visiblename.is_empty() {
            return Err(PackageParsingError::EmptyVisibleName);
        }

        let version = self.version.ok_or(PackageParsingError::MissingVersion)?;
        if version.is_empty() {
            return Err(PackageParsingError::EmptyVersion);
        }

        if self.srcname.is_none() && self.binname.is_none() && self.binnames.is_empty() {
            return Err(PackageParsingError::MissingPackageNames);
        }
        if self.srcname.as_ref().is_some_and(|name| name.is_empty()) {
            return Err(PackageParsingError::EmptySrcName);
        }
        if self.binname.as_ref().is_some_and(|name| name.is_empty())
            || self.binnames.iter().any(|name| name.is_empty())
        {
            return Err(PackageParsingError::EmptyBinName);
        }

        if !self.binnames.is_empty() && self.binname.is_some() {
            return Err(PackageParsingError::BinNameWithBinNames);
        }

        if !self.binnames.is_empty() && self.srcname.is_none() {
            return Err(PackageParsingError::BinNamesWithoutSrcName);
        }

        Ok(ParsedPackage {
            subrepo: self.subrepo,

            srcname: self.srcname,
            binname: self.binname,
            binnames: self.binnames.into_iter().unique().collect(),
            trackname: self.trackname,
            visiblename,
            projectname_seed,

            rawversion: self
                .rawversion
                .expect("rawversion is expected to be set as long as version is set"),

            arch: self.arch,

            maintainers: self.maintainers,
            category: self.category,
            summary: self.summary,
            licenses: self.licenses.into_iter().unique().collect(),

            extrafields: self.extrafields,

            cpe_vendor: self.cpe_vendor,
            cpe_product: self.cpe_product,
            cpe_edition: self.cpe_edition,
            cpe_lang: self.cpe_lang,
            cpe_sw_edition: self.cpe_sw_edition,
            cpe_target_sw: self.cpe_target_sw,
            cpe_target_hw: self.cpe_target_hw,
            cpe_other: self.cpe_other,

            links: self.links.into_iter().unique().collect(),

            version,

            flags: self.flags,
            flavors: self.flavors.into_iter().unique().collect(),
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    use std::assert_matches;

    fn make_test_package() -> PackageMaker {
        let mut pkg = PackageMaker::default();
        // set mandatory fields
        pkg.set_names(
            "foobar",
            NameType::DisplayName | NameType::ProjectNameSeed | NameType::SrcName,
        )
        .unwrap();
        pkg.set_version("1.2.3").unwrap();
        pkg
    }

    #[test]
    fn test_names() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("bin", NameType::BinName).unwrap();
        pkg.set_names("src", NameType::SrcName).unwrap();
        pkg.set_names("track", NameType::TrackName).unwrap();
        pkg.set_names("display", NameType::DisplayName).unwrap();
        pkg.set_names("project", NameType::ProjectNameSeed).unwrap();
        pkg.set_version("1.2.3").unwrap();
        let package = pkg.finalize().unwrap();

        assert_eq!(package.binname, Some("bin".to_string()));
        assert_eq!(package.srcname, Some("src".to_string()));
        assert_eq!(package.trackname, Some("track".to_string()));
        assert_eq!(package.visiblename, "display".to_string());
        assert_eq!(package.projectname_seed, "project".to_string());
    }

    #[test]
    fn test_set_version() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foobar", NameType::all()).unwrap();
        pkg.set_version("1.2.3").unwrap();
        let package = pkg.finalize().unwrap();

        assert_eq!(package.version, "1.2.3".to_string());
        assert_eq!(package.rawversion, "1.2.3".to_string());
    }

    #[test]
    fn test_set_version_with_raw() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foobar", NameType::all()).unwrap();
        pkg.set_version_with_raw("1.2.3", "0:1.2.3-4").unwrap();
        let package = pkg.finalize().unwrap();

        assert_eq!(package.version, "1.2.3".to_string());
        assert_eq!(package.rawversion, "0:1.2.3-4".to_string());
    }

    #[test]
    fn test_set_version_striped() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foobar", NameType::all()).unwrap();
        pkg.set_version_stripped(
            "0:1.2.3-4",
            &VersionStripper::default().strip_left(":").strip_right("-"),
        )
        .unwrap();
        let package = pkg.finalize().unwrap();

        assert_eq!(package.version, "1.2.3".to_string());
        assert_eq!(package.rawversion, "0:1.2.3-4".to_string());
    }

    #[test]
    fn test_summary() {
        let mut pkg = make_test_package();
        pkg.set_summary(" Foo bar ").unwrap();
        let package = pkg.finalize().unwrap();
        assert_eq!(package.summary.as_deref(), Some("Foo bar"));
    }

    #[test]
    fn test_summary_error() {
        let mut pkg = make_test_package();
        pkg.set_summary("Foo\nBar").unwrap();
        let package = pkg.finalize().unwrap();
        assert_eq!(package.summary.as_deref(), None);
    }

    #[test]
    fn test_binname() {
        let mut pkg = make_test_package();
        pkg.add_binname("A").unwrap();
        pkg.add_binname("B").unwrap();
        pkg.add_binnames(vec!["C".to_string(), "D".to_string()])
            .unwrap();
        assert_eq!(
            pkg.finalize().unwrap().binnames,
            vec![
                "A".to_string(),
                "B".to_string(),
                "C".to_string(),
                "D".to_string()
            ]
        );
    }

    #[test]
    fn test_binname_uniq() {
        let mut pkg = make_test_package();
        pkg.add_binname("A").unwrap();
        pkg.add_binname("A").unwrap();
        assert_eq!(pkg.finalize().unwrap().binnames, vec!["A".to_string()]);
    }

    #[test]
    fn test_err_binname_with_binnames() {
        let mut pkg = PackageMaker::default();
        pkg.set_names(
            "foo",
            NameType::DisplayName
                | NameType::ProjectNameSeed
                | NameType::BinName
                | NameType::SrcName,
        )
        .unwrap();
        pkg.add_binname("foo").unwrap();
        pkg.set_version("1.2.3").unwrap();
        assert_eq!(
            pkg.finalize(),
            Err(PackageParsingError::BinNameWithBinNames)
        );
    }

    #[test]
    fn test_err_binnames_without_srcname() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foo", NameType::DisplayName | NameType::ProjectNameSeed)
            .unwrap();
        pkg.add_binname("foo").unwrap();
        pkg.set_version("1.2.3").unwrap();
        assert_eq!(
            pkg.finalize(),
            Err(PackageParsingError::BinNamesWithoutSrcName)
        );
    }

    #[test]
    fn test_category() {
        let mut pkg = make_test_package();
        pkg.add_category("Foo").unwrap();
        pkg.add_category("Bar").unwrap();
        pkg.add_categories(vec!["Baz".to_string(), "Quux".to_string()])
            .unwrap();
        assert_eq!(pkg.finalize().unwrap().category, Some("Foo".to_string(),));
        /* TODO
        assert_eq!(
            pkg.finalize().unwrap().category,
            vec![
                "Foo".to_string(),
                "Bar".to_string(),
                "Baz".to_string(),
                "Quux".to_string()
            ]
        );*/
    }

    #[test]
    fn test_category_uniq() {
        let mut pkg = make_test_package();
        pkg.add_category("Foo").unwrap();
        pkg.add_category("Foo").unwrap();
        assert_eq!(pkg.finalize().unwrap().category, Some("Foo".to_string(),));
    }

    #[test]
    fn test_license() {
        let mut pkg = make_test_package();
        pkg.add_license("GPL2").unwrap();
        pkg.add_license("GPL3").unwrap();
        pkg.add_licenses(vec!["BSD2".to_string(), "BSD3".to_string()])
            .unwrap();
        assert_eq!(
            pkg.finalize().unwrap().licenses,
            vec![
                "GPL2".to_string(),
                "GPL3".to_string(),
                "BSD2".to_string(),
                "BSD3".to_string()
            ]
        );
    }

    #[test]
    fn test_license_uniq() {
        let mut pkg = make_test_package();
        pkg.add_license("GPL2").unwrap();
        pkg.add_license("GPL2").unwrap();
        assert_eq!(pkg.finalize().unwrap().licenses, vec!["GPL2".to_string(),]);
    }

    #[test]
    fn test_set_extra_field_one() {
        let mut pkg = make_test_package();
        pkg.set_extra_field_one("foo", "bar1");
        pkg.set_extra_field_one("foo", "bar2");
        let package = pkg.finalize().unwrap();
        assert_eq!(
            package.extrafields["foo"],
            ExtraField::OneValue("bar2".to_string())
        );
    }

    #[test]
    fn test_set_extra_field_many() {
        let mut pkg = make_test_package();
        pkg.set_extra_field_many("foo", ["bar1", "bar1"]);
        pkg.set_extra_field_many("foo", ["bar3", "bar4"]);
        let package = pkg.finalize().unwrap();
        assert_eq!(
            package.extrafields["foo"],
            ExtraField::ManyValues(vec!["bar3".to_string(), "bar4".to_string()])
        );
    }

    #[test]
    fn test_add_link_no_fragment() {
        let mut pkg = make_test_package();
        pkg.add_link(LinkType::UpstreamHomepage, "https://example.com/foo")
            .unwrap();
        let package = pkg.finalize().unwrap();
        assert_eq!(package.links.len(), 1);
        assert_eq!(package.links[0].r#type, LinkType::UpstreamHomepage);
        assert_eq!(package.links[0].url, "https://example.com/foo");
        assert_matches!(package.links[0].fragment, None);
        //assert!(package.log_lines.is_empty()); // TODO: for now logs are lost in finalization
    }

    #[test]
    fn test_add_link_with_fragment() {
        let mut pkg = make_test_package();
        pkg.add_link(LinkType::UpstreamHomepage, "https://example.com/foo#frag")
            .unwrap();
        let package = pkg.finalize().unwrap();
        assert_eq!(package.links.len(), 1);
        assert_eq!(package.links[0].r#type, LinkType::UpstreamHomepage);
        assert_eq!(package.links[0].url, "https://example.com/foo");
        assert_matches!(package.links[0].fragment.as_deref(), Some("frag"));
        //assert!(package.log_lines.is_empty()); // TODO: for now logs are lost in finalization
    }

    #[test]
    fn test_add_link_error() {
        let mut pkg = make_test_package();
        pkg.add_link(LinkType::UpstreamHomepage, "example.com/foo#frag")
            .unwrap();
        let package = pkg.finalize().unwrap();
        assert!(package.links.is_empty());
        //assert!(!package.log_lines.is_empty()); // TODO: for now logs are lost in finalization
    }

    #[test]
    fn test_add_links() {
        let mut pkg = make_test_package();
        pkg.add_links(
            LinkType::UpstreamHomepage,
            vec!["https://first.com/", "https://second.com/"],
        )
        .unwrap();
        let package = pkg.finalize().unwrap();
        assert_eq!(package.links.len(), 2);
    }

    #[test]
    fn test_add_link_normalization() {
        let mut pkg = make_test_package();
        pkg.add_link(LinkType::UpstreamHomepage, "HTTPS://EXAMPLE.COM/FooBar")
            .unwrap();
        let package = pkg.finalize().unwrap();
        assert_eq!(package.links[0].url, "https://example.com/FooBar");
    }

    #[test]
    fn test_arch() {
        let mut pkg = make_test_package();
        pkg.set_arch("x86").unwrap();
        pkg.set_arch("x64_64").unwrap();
        assert_eq!(pkg.finalize().unwrap().arch, Some("x64_64".into()));
    }

    #[test]
    fn test_arch_uniq() {
        let mut pkg = make_test_package();
        pkg.set_arch("x86").unwrap();
        pkg.set_arch("x86").unwrap();
        assert_eq!(pkg.finalize().unwrap().arch, Some("x86".into()));
    }

    #[test]
    fn test_flags() {
        let mut pkg = make_test_package();
        pkg.set_flags(PackageFlags::Incorrect | PackageFlags::Untrusted);
        assert_eq!(
            pkg.clone().finalize().unwrap().flags,
            PackageFlags::Incorrect | PackageFlags::Untrusted
        );
        pkg.set_flags(PackageFlags::Devel);
        pkg.clear_flags(PackageFlags::Incorrect);
        assert_eq!(
            pkg.finalize().unwrap().flags,
            PackageFlags::Devel | PackageFlags::Untrusted
        );
    }

    #[test]
    fn test_cpe() {
        let mut pkg = make_test_package();
        pkg.set_cpe("foo", "bar").unwrap();
        let package = pkg.finalize().unwrap();
        assert_eq!(package.cpe_vendor, Some("foo".into()));
        assert_eq!(package.cpe_product, Some("bar".into()));
    }
}
