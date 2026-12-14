// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

use serde_json::json;

use crate::parsing::parsers::create_parser_options_yaml;

/// One-shot parser run to be called from legacy python repology-updater.
#[derive(clap::Args)]
pub struct ParseForPythonCommand {
    /// Parser name
    #[arg(long = "parser", value_name = "PARSER")]
    parser_name: String,

    /// Parser options as YAML
    #[arg(long, value_name = "YAML")]
    parser_options: Option<String>,

    /// State path
    #[arg(long, value_name = "PATH")]
    state_path: PathBuf,
}

impl ParseForPythonCommand {
    pub fn run(&self) {
        let parser = create_parser_options_yaml(
            &self.parser_name,
            self.parser_options.as_deref().unwrap_or_default(),
        )
        .unwrap();

        let res = parser.parse(&self.state_path, &mut |package_maker| {
            serde_json::to_writer(
                std::io::stdout(),
                &json!(
                    {
                        "package": package_maker,
                    }
                ),
            )
            .unwrap();
            println!();
            Ok(())
        });

        println!(
            r#"{{"log":"Rust process peak RSS {}"}}"#,
            nix::sys::resource::getrusage(nix::sys::resource::UsageWho::RUSAGE_SELF)
                .unwrap()
                .max_rss()
        );

        if let Err(error) = res {
            serde_json::to_writer(
                std::io::stdout(),
                &json!({"exception": format!("{:#}", error)}),
            )
            .unwrap();
            println!();
        } else {
            println!(r#"{{"finish":true}}"#);
        }
    }
}
