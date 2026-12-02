// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

use crate::ruleset::Ruleset;

/// Parse and dump the ruleset
#[derive(clap::Args)]
pub struct DumpRulesetCommand {
    /// Path to the ruleset
    #[arg(long, value_name = "PATH")]
    ruleset_path: PathBuf,
}

impl DumpRulesetCommand {
    pub fn run(&self) {
        let ruleset = Ruleset::parse(&self.ruleset_path).unwrap();
        for rule in &ruleset.rules {
            print!("- {}", rule.to_yaml().unwrap());
        }
    }
}
