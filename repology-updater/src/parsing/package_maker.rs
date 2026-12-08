// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

pub mod normalization;

use std::borrow::Cow;
use std::collections::HashMap;

use bitflags::bitflags;
use serde::Serialize;

use repology_common::{LinkType, PackageFlags};

use crate::package::{ExtraField, Link, ParsedPackage};
use crate::parsing::error::PackageParsingError;
use crate::parsing::utils::version::VersionStripper;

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
}

impl PackageMaker {
    pub fn set_names(&mut self, name: impl Into<String>, name_types: NameType) -> &mut Self {
        // TODO: strip, forbid newlines
        let name = name.into();
        if name_types.contains(NameType::SrcName) {
            if self.srcname.is_some() {
                panic!("SrcName set twice");
            }
            self.srcname = Some(name.clone());
        }
        if name_types.contains(NameType::BinName) {
            if self.binname.is_some() {
                panic!("BinName set twice");
            }
            self.binname = Some(name.clone());
        }
        if name_types.contains(NameType::TrackName) {
            if self.trackname.is_some() {
                panic!("TrackName set twice");
            }
            self.trackname = Some(name.clone());
        }
        if name_types.contains(NameType::DisplayName) {
            if self.visiblename.is_some() {
                panic!("DisplayName set twice");
            }
            self.visiblename = Some(name.clone());
        }
        if name_types.contains(NameType::ProjectNameSeed) {
            if self.projectname_seed.is_some() {
                panic!("ProjectNameSeed set twice");
            }
            self.projectname_seed = Some(name);
        }
        self
    }

    pub fn add_binname(&mut self, binname: impl Into<String>) -> &mut Self {
        self.binnames.push(binname.into());
        self
    }

    pub fn add_binnames(
        &mut self,
        binnames: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        binnames.into_iter().for_each(|binname| {
            self.add_binname(binname);
        });
        self
    }

    pub fn set_version(&mut self, version: impl Into<String>) -> &mut Self {
        // TODO: strip, forbid newlines
        let version = version.into();
        self.rawversion = Some(version.clone());
        self.version = Some(version);
        self
    }

    pub fn set_version_with_raw(
        &mut self,
        version: impl Into<String>,
        raw_version: impl Into<String>,
    ) -> &mut Self {
        // TODO: strip, forbid newlines
        let version = version.into();
        self.rawversion = Some(raw_version.into());
        self.version = Some(version);
        self
    }

    pub fn set_version_stripped(
        &mut self,
        version: impl Into<String>,
        stripper: &VersionStripper,
    ) -> &mut Self {
        // TODO: strip, forbid newlines
        let version = version.into();
        let stripped = stripper.apply(&version).to_string();
        self.rawversion = Some(version);
        self.version = Some(stripped);
        self
    }

    pub fn set_summary(&mut self, summary: impl Into<String>) -> &mut Self {
        // TODO: strip, limit length
        self.summary = Some(summary.into());
        self
    }

    pub fn add_maintainer(&mut self, maintainer: impl Into<String>) -> &mut Self {
        // TODO: strip, forbid newlines, lowercase, unicalize
        self.maintainers.push(maintainer.into());
        self
    }

    pub fn add_maintainers(
        &mut self,
        maintainers: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        maintainers.into_iter().for_each(|maintainer| {
            self.add_maintainer(maintainer);
        });
        self
    }

    pub fn add_category(&mut self, category: impl Into<String>) -> &mut Self {
        // TODO: allow multiple categories
        // TODO: strip, forbid newlines
        // TODO: unicalize
        if self.category.is_none() {
            self.category = Some(category.into());
        }
        self
    }

    pub fn add_categories(
        &mut self,
        categories: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        categories.into_iter().for_each(|category| {
            self.add_category(category);
        });
        self
    }

    pub fn add_license(&mut self, license: impl Into<String>) -> &mut Self {
        // TODO: strip, forbid newlines
        // TODO: unicalize
        self.licenses.push(license.into());
        self
    }

    #[cfg_attr(
        not(test),
        expect(unused, reason = "will be used in parsers which are not there yet")
    )]
    pub fn add_licenses(
        &mut self,
        licenses: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        licenses.into_iter().for_each(|license| {
            self.add_license(license);
        });
        self
    }

    pub fn add_link<'a>(
        &mut self,
        link_type: LinkType,
        url: impl Into<Cow<'a, str>>,
    ) -> Result<&mut Self, PackageMakerError> {
        let url = url.into();
        if let Some((url, fragment)) = url.split_once('#') {
            self.links.push(Link {
                r#type: link_type,
                url: normalization::normalize_url(url.into()).map_err(|error| {
                    PackageMakerError::InvalidFieldValue {
                        field: "link",
                        error,
                    }
                })?,
                fragment: Some(fragment.to_owned()),
            });
        } else {
            self.links.push(Link {
                r#type: link_type,
                url: normalization::normalize_url(url).map_err(|error| {
                    PackageMakerError::InvalidFieldValue {
                        field: "link",
                        error,
                    }
                })?,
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
        urls.into_iter()
            .try_for_each(|url| self.add_link(link_type, url).map(|_| ()))?;
        Ok(self)
    }

    pub fn set_extra_field_one(&mut self, name: &str, value: impl Into<String>) {
        self.extrafields
            .insert(name.to_string(), ExtraField::OneValue(value.into()));
    }

    pub fn set_extra_field_many(
        &mut self,
        name: &str,
        values: impl IntoIterator<Item = impl Into<String>>,
    ) {
        let vec: Vec<_> = values.into_iter().map(|v| v.into()).collect();
        if !vec.is_empty() {
            self.extrafields
                .insert(name.to_string(), ExtraField::ManyValues(vec));
        }
    }

    pub fn set_arch(&mut self, arch: impl Into<String>) -> &mut Self {
        // TODO: strip, limit length
        self.arch = Some(arch.into());
        self
    }

    pub fn set_flags(&mut self, flags: PackageFlags) -> &mut Self {
        self.flags |= flags;
        self
    }

    // TODO: Switch these to plain tracing logging, which is captured
    // during package parsing with tracing::subscriber::with_default
    #[expect(unused, reason = "not used in any parsers yet")]
    pub fn log_info(&mut self, message: impl Into<String>) -> &mut Self {
        self.log_lines.push(LogLine {
            severity: LogSeverity::Notice,
            message: message.into(),
        });
        self
    }

    #[expect(unused, reason = "not used in any parsers yet")]
    pub fn log_warn(&mut self, message: impl Into<String>) -> &mut Self {
        self.log_lines.push(LogLine {
            severity: LogSeverity::Warning,
            message: message.into(),
        });
        self
    }

    #[expect(unused, reason = "not used in any parsers yet")]
    pub fn log_error(&mut self, message: impl Into<String>) -> &mut Self {
        self.log_lines.push(LogLine {
            severity: LogSeverity::Error,
            message: message.into(),
        });
        self
    }

    #[cfg_attr(
        not(test),
        expect(unused, reason = "will be used in parsers which are not there yet")
    )]
    pub fn clear_flags(&mut self, flags: PackageFlags) -> &mut Self {
        self.flags &= !flags;
        self
    }

    pub fn set_cpe(&mut self, vendor: impl Into<String>, product: impl Into<String>) -> &mut Self {
        self.cpe_vendor = Some(vendor.into());
        self.cpe_product = Some(product.into());
        self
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
            binnames: self.binnames, //.map(|binnames| binnames.into_iter().unique().collect()),
            trackname: self.trackname,
            visiblename,
            projectname_seed: projectname_seed.clone(),

            rawversion: self
                .rawversion
                .expect("rawversion is expected to be set as long as version is set"),

            arch: self.arch,

            maintainers: self.maintainers,
            category: self.category,
            summary: self.summary,
            licenses: self.licenses,

            extrafields: self.extrafields,

            cpe_vendor: self.cpe_vendor,
            cpe_product: self.cpe_product,
            cpe_edition: self.cpe_edition,
            cpe_lang: self.cpe_lang,
            cpe_sw_edition: self.cpe_sw_edition,
            cpe_target_sw: self.cpe_target_sw,
            cpe_target_hw: self.cpe_target_hw,
            cpe_other: self.cpe_other,

            links: self.links,

            version,

            flags: self.flags,
            flavors: self.flavors,
        })
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    #[test]
    #[should_panic]
    fn test_panic_double_srcname() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foo", NameType::SrcName);
        pkg.set_names("foo", NameType::SrcName);
    }

    #[test]
    #[should_panic]
    fn test_panic_double_binname() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foo", NameType::BinName);
        pkg.set_names("foo", NameType::BinName);
    }

    #[test]
    #[should_panic]
    fn test_panic_double_trackname() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foo", NameType::TrackName);
        pkg.set_names("foo", NameType::TrackName);
    }

    #[test]
    #[should_panic]
    fn test_panic_double_displayname() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foo", NameType::DisplayName);
        pkg.set_names("foo", NameType::DisplayName);
    }

    #[test]
    #[should_panic]
    fn test_panic_double_projectname_seed() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foo", NameType::ProjectNameSeed);
        pkg.set_names("foo", NameType::ProjectNameSeed);
    }

    #[test]
    fn test_names() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("bin", NameType::BinName);
        pkg.set_names("src", NameType::SrcName);
        pkg.set_names("track", NameType::TrackName);
        pkg.set_names("display", NameType::DisplayName);
        pkg.set_names("project", NameType::ProjectNameSeed);
        pkg.set_version("1.2.3");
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
        pkg.set_names("foobar", NameType::all());
        pkg.set_version("1.2.3");
        let package = pkg.finalize().unwrap();

        assert_eq!(package.version, "1.2.3".to_string());
        assert_eq!(package.rawversion, "1.2.3".to_string());
    }

    #[test]
    fn test_set_version_with_raw() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foobar", NameType::all());
        pkg.set_version_with_raw("1.2.3", "0:1.2.3-4");
        let package = pkg.finalize().unwrap();

        assert_eq!(package.version, "1.2.3".to_string());
        assert_eq!(package.rawversion, "0:1.2.3-4".to_string());
    }

    #[test]
    fn test_set_version_striped() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foobar", NameType::all());
        pkg.set_version_stripped(
            "0:1.2.3-4",
            &VersionStripper::default().strip_left(":").strip_right("-"),
        );
        let package = pkg.finalize().unwrap();

        assert_eq!(package.version, "1.2.3".to_string());
        assert_eq!(package.rawversion, "0:1.2.3-4".to_string());
    }

    fn finalize_test_package(mut pkg: PackageMaker) -> ParsedPackage {
        // set mandatory fields
        // XXX: provide in PackageMaker API and use here a way to
        // check whether the field has been set before
        pkg.set_names(
            "foobar",
            NameType::DisplayName | NameType::ProjectNameSeed | NameType::SrcName,
        );
        pkg.set_version("1.2.3");
        pkg.finalize().unwrap()
    }

    #[test]
    fn test_binname() {
        let mut pkg = PackageMaker::default();
        pkg.add_binname("A");
        pkg.add_binname("B");
        pkg.add_binnames(vec!["C".to_string(), "D".to_string()]);
        assert_eq!(
            finalize_test_package(pkg).binnames,
            vec![
                "A".to_string(),
                "B".to_string(),
                "C".to_string(),
                "D".to_string()
            ]
        );
    }

    #[test]
    #[ignore = "unicalization not implemented yet"]
    fn test_binname_uniq() {
        let mut pkg = PackageMaker::default();
        pkg.add_binname("A");
        pkg.add_binname("A");
        assert_eq!(finalize_test_package(pkg).binnames, vec!["A".to_string()]);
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
        );
        pkg.add_binname("foo");
        pkg.set_version("1.2.3");
        assert_eq!(
            pkg.finalize(),
            Err(PackageParsingError::BinNameWithBinNames)
        );
    }

    #[test]
    fn test_err_binnames_without_srcname() {
        let mut pkg = PackageMaker::default();
        pkg.set_names("foo", NameType::DisplayName | NameType::ProjectNameSeed);
        pkg.add_binname("foo");
        pkg.set_version("1.2.3");
        assert_eq!(
            pkg.finalize(),
            Err(PackageParsingError::BinNamesWithoutSrcName)
        );
    }

    #[test]
    fn test_category() {
        let mut pkg = PackageMaker::default();
        pkg.add_category("Foo");
        pkg.add_category("Bar");
        pkg.add_categories(vec!["Baz".to_string(), "Quux".to_string()]);
        assert_eq!(
            finalize_test_package(pkg).category,
            Some("Foo".to_string(),)
        );
        /* TODO
        assert_eq!(
            finalize_test_package(pkg).category,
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
        let mut pkg = PackageMaker::default();
        pkg.add_category("Foo");
        pkg.add_category("Foo");
        assert_eq!(
            finalize_test_package(pkg).category,
            Some("Foo".to_string(),)
        );
    }

    #[test]
    fn test_license() {
        let mut pkg = PackageMaker::default();
        pkg.add_license("GPL2");
        pkg.add_license("GPL3");
        pkg.add_licenses(vec!["BSD2".to_string(), "BSD3".to_string()]);
        assert_eq!(
            finalize_test_package(pkg).licenses,
            vec![
                "GPL2".to_string(),
                "GPL3".to_string(),
                "BSD2".to_string(),
                "BSD3".to_string()
            ]
        );
    }

    #[test]
    #[ignore = "unicalization not implemented yet"]
    fn test_license_uniq() {
        let mut pkg = PackageMaker::default();
        pkg.add_license("GPL2");
        pkg.add_license("GPL2");
        assert_eq!(
            finalize_test_package(pkg).licenses,
            vec!["GPL2".to_string(),]
        );
    }

    #[test]
    fn test_set_extra_field_one() {
        let mut pkg = PackageMaker::default();
        pkg.set_extra_field_one("foo", "bar1");
        pkg.set_extra_field_one("foo", "bar2");
        let package = finalize_test_package(pkg);
        assert_eq!(
            package.extrafields["foo"],
            ExtraField::OneValue("bar2".to_string())
        );
    }

    #[test]
    fn test_set_extra_field_many() {
        let mut pkg = PackageMaker::default();
        pkg.set_extra_field_many("foo", ["bar1", "bar1"]);
        pkg.set_extra_field_many("foo", ["bar3", "bar4"]);
        let package = finalize_test_package(pkg);
        assert_eq!(
            package.extrafields["foo"],
            ExtraField::ManyValues(vec!["bar3".to_string(), "bar4".to_string()])
        );
    }

    #[test]
    fn test_add_link_no_fragment() {
        let mut pkg = PackageMaker::default();
        pkg.add_link(LinkType::UpstreamHomepage, "https://example.com/")
            .unwrap();
        let package = finalize_test_package(pkg);
        assert_eq!(
            package.links,
            vec![Link {
                r#type: LinkType::UpstreamHomepage,
                url: "https://example.com/".to_string(),
                fragment: None,
            }],
        );
    }

    #[test]
    fn test_add_link_with_fragment() {
        let mut pkg = PackageMaker::default();
        pkg.add_link(LinkType::UpstreamHomepage, "https://example.com/foo#frag")
            .unwrap();
        let package = finalize_test_package(pkg);
        assert_eq!(
            package.links,
            vec![Link {
                r#type: LinkType::UpstreamHomepage,
                url: "https://example.com/foo".to_string(),
                fragment: Some("frag".to_string()),
            }],
        );
    }

    #[test]
    fn test_add_link_normalization() {
        let mut pkg = PackageMaker::default();
        pkg.add_link(LinkType::UpstreamHomepage, "HTTPS://EXAMPLE.COM/FooBar")
            .unwrap();
        let package = finalize_test_package(pkg);
        assert_eq!(package.links[0].url, "https://example.com/FooBar");
    }

    #[test]
    fn test_arch() {
        let mut pkg = PackageMaker::default();
        pkg.set_arch("x86");
        pkg.set_arch("x64_64");
        assert_eq!(finalize_test_package(pkg).arch, Some("x64_64".into()));
    }

    #[test]
    fn test_flags() {
        let mut pkg = PackageMaker::default();
        pkg.set_flags(PackageFlags::Incorrect | PackageFlags::Untrusted);
        assert_eq!(
            finalize_test_package(pkg.clone()).flags,
            PackageFlags::Incorrect | PackageFlags::Untrusted
        );
        pkg.set_flags(PackageFlags::Devel);
        pkg.clear_flags(PackageFlags::Incorrect);
        assert_eq!(
            finalize_test_package(pkg).flags,
            PackageFlags::Devel | PackageFlags::Untrusted
        );
    }

    #[test]
    fn test_cpe() {
        let mut pkg = PackageMaker::default();
        pkg.set_cpe("foo", "bar");
        let package = finalize_test_package(pkg);
        assert_eq!(package.cpe_vendor, Some("foo".into()));
        assert_eq!(package.cpe_product, Some("bar".into()));
    }
}
