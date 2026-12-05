// SPDX-FileCopyrightText: Copyright 2026 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

mod dump_repositories;
mod dump_ruleset;
mod fetch;
mod fetch_parse;
mod parse;
mod parse_for_python;
mod update;

use std::future::Future;

#[derive(clap::Subcommand)]
#[command(version = None)]
pub enum Commands {
    Fetch(fetch::FetchCommand),
    Parse(parse::ParseCommand),
    ParseForPython(parse_for_python::ParseForPythonCommand),
    FetchParse(fetch_parse::FetchParseCommand),
    Update(update::UpdateCommand),
    DumpRuleset(dump_ruleset::DumpRulesetCommand),
    DumpRepositories(dump_repositories::DumpRepositoriesCommand),
}

fn block_on<F: Future>(f: F) -> F::Output {
    tokio::runtime::Runtime::new()
        .expect("failed to build tokio runtime")
        .block_on(f)
}

impl Commands {
    pub fn run(&self) {
        match self {
            Self::Fetch(cmd) => block_on(cmd.run()),
            Self::Parse(cmd) => cmd.run(),
            Self::ParseForPython(cmd) => cmd.run(),
            Self::FetchParse(cmd) => block_on(cmd.run()),
            Self::Update(cmd) => block_on(cmd.run()),
            Self::DumpRuleset(cmd) => cmd.run(),
            Self::DumpRepositories(cmd) => cmd.run(),
        }
    }
}
