// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

mod debian;
mod freebsd;
mod repodata;
mod stalix;
mod tincan;
mod yacp;

use crate::parsing::parser::PackageParser;

pub fn create_parser_options_yaml(
    name: &str,
    options_yaml: &str,
) -> anyhow::Result<Box<dyn PackageParser>> {
    create_parser_options_json(
        name,
        if options_yaml.is_empty() {
            serde_json::Value::Object(Default::default())
        } else {
            serde_saphyr::from_str::<serde_json::Value>(options_yaml)?
        },
    )
}

pub fn create_parser_options_json(
    name: &str,
    options: serde_json::Value,
) -> anyhow::Result<Box<dyn PackageParser>> {
    match name {
        "FreeBsdParser" | "FreeBSDIndexParser" => Ok(Box::new(freebsd::FreeBsdParser {})),
        "StalIxParser" | "StalixJsonParser" => Ok(Box::new(stalix::StalIxParser {})),
        "TinCanParser" | "TinCanGitParser" => Ok(Box::new(tincan::TinCanParser {})),
        "YacpParser" | "YACPJsonParser" => Ok(Box::new(yacp::YacpParser {})),
        "RepodataParser" => {
            let options: repodata::RepodataParserOptions = serde_json::from_value(options)?;
            Ok(Box::new(repodata::RepodataParser::new(options)))
        }
        "DebianSourcesParser" => {
            let options: debian::DebianParserOptions = serde_json::from_value(options)?;
            Ok(Box::new(debian::DebianSourcesParser::new(options)?))
        }
        "WakeMeOpsPackagesParser" => {
            let options: debian::DebianParserOptions = serde_json::from_value(options)?;
            Ok(Box::new(debian::WakeMeOpsPackagesParser::new(options)?))
        }
        "OpenWrtPackagesParser" => {
            let options: debian::DebianParserOptions = serde_json::from_value(options)?;
            Ok(Box::new(debian::OpenWrtPackagesParser::new(options)?))
        }
        _ => Err(anyhow::anyhow!("unknown parser class name `{name}`")),
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests {
    use super::*;

    #[test]
    fn test_create() {
        assert!(create_parser_options_yaml("DebianSourcesParser", "").is_ok());
    }

    #[test]
    fn test_create_invalid() {
        assert!(create_parser_options_yaml("NonexistintParser", "").is_err());
    }
}
