// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

use crate::repositories::raw::RepositoryRegistry;

/// Parse and dump repositories registry
#[derive(clap::Args)]
pub struct DumpRepositoriesCommand {
    /// Path to repositories registry
    #[arg(long, value_name = "PATH")]
    repositories_path: PathBuf,
}

impl DumpRepositoriesCommand {
    pub fn run(&self) {
        print!(
            "{}",
            RepositoryRegistry::parse(&self.repositories_path)
                .unwrap()
                .dump_to_string()
                .unwrap()
        );
    }
}
